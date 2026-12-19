//! Folder danych programu i porównywanie ścieżek Windows.

/// %APPDATA%\pixtree (ustawienia, historia, plan). Zmienna PIXTREE_HOME podmienia folder w testach.
pub fn data_dir() -> std::path::PathBuf {
    let d = std::env::var_os("PIXTREE_HOME")
        .map(Into::into)
        .unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("pixtree"));
    let _ = std::fs::create_dir_all(&d);
    d
}
/// Porównanie ścieżek Windows: bez wielkości liter i końcowego '\'.
pub fn norm(p: &str) -> String {
    let s = p.replace('/', "\\").to_lowercase();
    s.trim_end_matches('\\').to_string()
}
/// Czy `p` leży w `dir` (albo nim jest).
pub fn inside(p: &str, dir: &str) -> bool {
    let (p, d) = (norm(p), norm(dir));
    p == d || (p.starts_with(&d) && p.as_bytes().get(d.len()) == Some(&b'\\'))
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn containment() {
        assert!(inside("C:\\A\\b", "c:/a/") && !inside("C:\\Ab", "C:\\A") && inside("C:\\x", "C:\\"));
    }
}
