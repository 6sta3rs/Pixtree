//! Czat o uwadze: pytanie do modelu z zawartością folderu i odpowiedź zamieniona w propozycję.
use crate::{clean, drive_path, new_id, notes, now, refuse, submit, Item, Note, Proposal, Turn};
use px_core::{inside, norm, tr, trf};
use px_plan::{Kind, Op, Plan};

/// tyle ostatnich wiadomości rozmowy idzie do modelu; starsze tylko rozdymałyby pytanie
const HISTORY: usize = 12;
/// tyle zmian w jednej propozycji z czatu, jak u agentów MCP
const MAX_OPS: usize = 1000;

/// Dopisuje wiadomość do rozmowy przy uwadze.
pub fn say(id: &str, t: Turn) -> Result<(), String> {
    let mut v = notes();
    let n = v.iter_mut().find(|n| n.id == id).ok_or(tr!("Nie ma takiej uwagi", "No such note"))?;
    n.chat.push(Turn { text: clean(&t.text, 4000), ..t });
    crate::notes::save(&v)
}
/// Zamiast odpowiedzi przyszedł błąd: pytanie można ponowić, a model tego błędu nie czyta.
// ponytail: po treści, bo tak są zapisane też dawne rozmowy
pub fn failed(t: &Turn) -> bool {
    !t.me && ["Błąd: ", "Error: "].iter().any(|p| t.text.starts_with(p))
}
/// `listing`: (pełna ścieżka, rozmiar) rzeczy w folderze; `drives`: (dysk, wolne miejsce);
/// `reply_en` i `names`: z `chat_langs`.
pub fn chat_prompt(
    n: &Note,
    listing: &[(String, String)],
    drives: &[(String, String)],
    planned: &[String],
    reply_en: bool,
    names: &str,
) -> String {
    let mut s = String::from(
        "You help the user tidy disks in pixtree, a Windows disk space app. The user left a note on a folder.\n",
    );
    s += &format!("Folder: {}\n\nContents (full path, size):\n", n.path);
    for (p, z) in listing.iter().take(80) {
        s += &format!("{p}  {z}\n")
    }
    if !drives.is_empty() {
        s += "\nDrives (root, free space); a target may be on any of them:\n";
        for (p, z) in drives {
            s += &format!("{p}  {z}\n")
        }
    }
    if !planned.is_empty() {
        s += "\nAlready in the user's plan (not done yet; to undo one, tell the user to remove it from the plan):\n";
        for l in planned {
            s += &format!("{l}\n")
        }
    }
    s += &format!("\nUser's note: {}\n", n.text);
    let chat: Vec<_> = n.chat.iter().filter(|t| !failed(t)).collect();
    if !chat.is_empty() {
        s += "\nConversation so far:\n";
        for t in &chat[chat.len().saturating_sub(HISTORY)..] {
            s += &format!("{}: {}\n", if t.me { "User" } else { "You" }, t.text)
        }
    }
    s += &format!(
        "\nReply briefly (at most 4 sentences) in {}. You cannot change anything yourself: \
         if changes make sense, end your reply with a block the user approves in pixtree:\n\
         ```pixtree\nrename \"C:\\full\\path\" -> \"C:\\full\\new-name\"\nmove \"C:\\full\\path\" -> \"D:\\full\\target\\path\"\ndelete \"C:\\full\\path\"\n```\n\
         Use only full paths. Change only things from the contents above. {}\n",
        if reply_en { "English" } else { "Polish" },
        names
    );
    s
}
/// Język odpowiedzi i zdanie o nazwach dla modelu z ustawień `ai_lang` i `ai_names`
/// (0 jak program, 1 polski, 2 angielski, nazwy także 3 = bez zmian). Zwraca (odpowiedź po angielsku, zdanie).
pub fn chat_langs(ai_lang: u8, ai_names: u8, app_en: bool) -> (bool, &'static str) {
    let en = |v: u8| match v {
        1 => Some(false),
        2 => Some(true),
        0 => Some(app_en),
        _ => None,
    };
    let names = match en(ai_names) {
        Some(false) => "Name new folders in Polish.",
        Some(true) => "Name new folders in English.",
        None => "Keep the language of existing names.",
    };
    (en(ai_lang).unwrap_or(app_en), names)
}
/// Ta sama ochrona co przy propozycjach agentów MCP, a do tego model rusza tylko to, co leży w folderze uwagi.
fn checked(n: &Note, mut op: Op) -> Result<Op, String> {
    op.src = drive_path(&op.src)?;
    if op.kind != Kind::NewDir {
        if !inside(&op.src, &n.path) {
            return Err(trf!("{} leży poza folderem uwagi", "{} is outside the note's folder", op.src));
        }
        if std::fs::symlink_metadata(&op.src).is_err() {
            return Err(trf!("nie ma na dysku: {}", "not on disk: {}", op.src));
        }
    }
    // kopiowanie nie rusza źródła
    if let Some(r) = (op.kind != Kind::Copy).then(|| refuse(&op.src)).flatten() {
        return Err(trf!("miejsce chronione: {} ({r})", "protected: {} ({r})", op.src));
    }
    if !op.dst.is_empty() {
        op.dst = drive_path(&op.dst)?;
        let dir = |p: &str| norm(p.rsplit_once('\\').map_or("", |x| x.0));
        if op.kind == Kind::Rename && dir(&op.dst) != dir(&op.src) {
            return Err(
                tr!("zmiana nazwy musi zostać w tym samym folderze", "a rename must stay in the same folder").into()
            );
        }
        if let Some(r) = refuse(&op.dst) {
            return Err(trf!("cel chroniony: {} ({r})", "protected target: {} ({r})", op.dst));
        }
    }
    Ok(op)
}
/// Tekst odpowiedzi bez bloku zmian i propozycja z tego bloku (None, gdy model nic nie proponuje).
/// Jedna zła ścieżka odrzuca całą propozycję. `size`: rozmiar ścieżki ze skanu.
pub fn chat_reply(
    n: &Note,
    model: &str,
    reply: &str,
    size: impl Fn(&str) -> u64,
) -> (String, Result<Option<String>, String>) {
    let (text, block) = match reply.split_once("```pixtree") {
        Some((a, b)) => (a.trim().to_string(), b.split("```").next().unwrap_or("").to_string()),
        None => (reply.trim().to_string(), String::new()),
    };
    if block.trim().is_empty() {
        return (text, Ok(None));
    }
    let r = Plan::parse(&block, std::path::Path::new(&n.path)).and_then(|p| {
        let mut items = vec![];
        for op in p.ops.into_iter().take(MAX_OPS) {
            let op = checked(n, op)?;
            items.push(Item { size: if op.kind == Kind::NewDir { 0 } else { size(&op.src) }, op, why: String::new() })
        }
        let id = new_id();
        let pr = Proposal {
            id: id.clone(),
            who: format!("pixtree-chat ({})", clean(model, 60)),
            reason: n.text.clone(),
            when: now(),
            items,
        };
        submit(&pr).map(|_| Some(id))
    });
    (text, r)
}
