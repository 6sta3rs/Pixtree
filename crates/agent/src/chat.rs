//! Czat o uwadze: pytanie do modelu z zawartością folderu i odpowiedź zamieniona w propozycję.
use crate::{clean, new_id, notes, now, submit, Item, Note, Proposal, Turn};
use px_core::tr;
use px_plan::Plan;

/// Dopisuje wiadomość do rozmowy przy uwadze.
pub fn say(id: &str, t: Turn) -> Result<(), String> {
    let mut v = notes();
    let n = v.iter_mut().find(|n| n.id == id).ok_or(tr!("Nie ma takiej uwagi", "No such note"))?;
    n.chat.push(Turn { text: clean(&t.text, 4000), ..t });
    crate::notes::save(&v)
}
/// `listing`: (pełna ścieżka, rozmiar) rzeczy w folderze; `lang`: w jakim języku odpowiadać i nazywać.
pub fn chat_prompt(n: &Note, listing: &[(String, String)], planned: &[String], reply_en: bool, names: &str) -> String {
    let mut s = String::from(
        "You help the user tidy disks in pixtree, a Windows disk space app. The user left a note on a folder.\n",
    );
    s += &format!("Folder: {}\n\nContents (full path, size):\n", n.path);
    for (p, z) in listing.iter().take(80) {
        s += &format!("{p}  {z}\n")
    }
    if !planned.is_empty() {
        s += "\nAlready in the user's plan (not done yet; to undo one, tell the user to remove it from the plan):\n";
        for l in planned {
            s += &format!("{l}\n")
        }
    }
    s += &format!("\nUser's note: {}\n", n.text);
    if !n.chat.is_empty() {
        s += "\nConversation so far:\n";
        for t in &n.chat {
            s += &format!("{}: {}\n", if t.me { "User" } else { "You" }, t.text)
        }
    }
    s += &format!(
        "\nReply briefly (at most 4 sentences) in {}. You cannot change anything yourself: \
         if changes make sense, end your reply with a block the user approves in pixtree:\n\
         ```pixtree\nrename \"C:\\full\\path\" -> \"C:\\full\\new-name\"\nmove \"C:\\full\\path\" -> \"D:\\full\\target\\path\"\ndelete \"C:\\full\\path\"\n```\n\
         Use only full paths from the contents above. {}\n",
        if reply_en { "English" } else { "Polish" },
        names
    );
    s
}
/// Tekst odpowiedzi bez bloku zmian i propozycja z tego bloku (None, gdy model nic nie proponuje).
pub fn chat_reply(n: &Note, model: &str, reply: &str) -> (String, Result<Option<String>, String>) {
    let (text, block) = match reply.split_once("```pixtree") {
        Some((a, b)) => (a.trim().to_string(), b.split("```").next().unwrap_or("").to_string()),
        None => (reply.trim().to_string(), String::new()),
    };
    if block.trim().is_empty() {
        return (text, Ok(None));
    }
    let r = Plan::parse(&block, std::path::Path::new(&n.path)).and_then(|p| {
        let items = p.ops.into_iter().map(|op| Item { op, size: 0, why: String::new() }).collect();
        let id = new_id();
        let pr = Proposal {
            id: id.clone(),
            who: format!("pixtree-chat ({model})"),
            reason: n.text.clone(),
            when: now(),
            items,
        };
        submit(&pr).map(|_| Some(id))
    });
    (text, r)
}
