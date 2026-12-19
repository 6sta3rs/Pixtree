//! Ścieżki: skracanie do wyświetlenia i położenie plików programu.
use px_core::inside;

pub fn home() -> String {
    std::env::var("USERPROFILE").unwrap_or_default()
}
/// "C:\Users\ja\Desktop" -> "~\Desktop"
pub fn short(p: &str) -> String {
    let h = home();
    if !h.is_empty() && inside(p, &h) && p.len() > h.len() {
        format!("~{}", &p[h.len()..])
    } else {
        p.to_string()
    }
}
/// Koniec ścieżki jest ważniejszy niż początek: "C:…\Web\CMS"
pub fn tail(p: &str, max: usize) -> String {
    if p.chars().count() <= max {
        return p.to_string();
    }
    let parts: Vec<&str> = p.split('\\').collect();
    let mut t = parts.last().unwrap_or(&"").to_string();
    for c in parts.iter().skip(1).rev().skip(1) {
        if t.chars().count() + c.chars().count() + parts[0].len() + 3 > max {
            break;
        }
        t = format!("{c}\\{t}");
    }
    format!("{}…\\{t}", parts[0])
}
/// Gdzie kładziemy plik testowy: na dysku systemowym bez administratora zostaje tylko folder użytkownika.
pub fn bench_dir(root: &str, admin: bool) -> String {
    let t = std::env::temp_dir().to_string_lossy().to_string();
    if !admin && inside(&t, root) {
        t.trim_end_matches('\\').to_string() + "\\"
    } else {
        root.to_string()
    }
}
pub fn plan_file() -> std::path::PathBuf {
    px_core::data_dir().join("plan.filemap")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn long_path_keeps_its_end() {
        assert_eq!(tail("C:\\Users\\ja\\Web\\CMS", 12), "C:…\\Web\\CMS");
    }
}
