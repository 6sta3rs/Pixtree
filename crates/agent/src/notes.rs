//! Uwagi użytkownika dla agenta: „ten folder ma złą nazwę, zrób z nim to i to”.
use crate::{
    clean,
    files::{json, write_atomic},
    new_id, now, Note,
};
use px_core::{data_dir, norm, tr};

fn file() -> std::path::PathBuf {
    data_dir().join("uwagi.json")
}
/// Wszystkie uwagi, najstarsza pierwsza. Brak albo uszkodzony plik = brak uwag.
pub fn notes() -> Vec<Note> {
    std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
// ponytail: czytaj-zmień-zapisz bez blokady; okno i agent rzadko piszą w tej samej chwili
pub(crate) fn save(v: &[Note]) -> Result<(), String> {
    write_atomic(&file(), &json(&v)?)
}
/// Nowa albo zmieniona uwaga do ścieżki. Pusty tekst usuwa uwagę.
pub fn set_note(path: &str, text: &str) -> Result<(), String> {
    let text = clean(&text.replace(['\r', '\n'], " "), 1000);
    let mut v = notes();
    let at = v.iter().position(|n| norm(&n.path) == norm(path));
    match (at, text.is_empty()) {
        (Some(i), true) => {
            v.remove(i);
        }
        (Some(i), false) => {
            v[i].text = text;
            v[i].answer.clear();
            v[i].when = now()
        }
        (None, false) => {
            v.push(Note { id: new_id(), path: path.into(), text, when: now(), answer: String::new(), chat: vec![] })
        }
        (None, true) => return Ok(()),
    }
    save(&v)
}
/// Odpowiedź agenta: co zrobił z uwagą (np. „zaproponowałem zmianę nazwy”).
pub fn answer_note(id: &str, answer: &str) -> Result<Note, String> {
    let mut v = notes();
    let n = v.iter_mut().find(|n| n.id == id).ok_or(tr!("Nie ma takiej uwagi", "No such note"))?;
    n.answer = clean(answer, 500);
    let out = n.clone();
    save(&v)?;
    Ok(out)
}
