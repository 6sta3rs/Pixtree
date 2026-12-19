//! Wspólny model drzewa dysku. Reszta modułów (skan, plan, narzędzia, okno) opiera się tylko na tym.
pub mod lang;
pub mod store;
pub mod tree;
pub use tree::*;

/// 21474836480 -> "20,0 GB"
pub fn fmt_size(b: u64) -> String {
    let (mut v, mut i) = (b as f64, 0);
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    while v >= 1023.95 && i < 4 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{b} B")
    } else {
        format!("{v:.1} {}", U[i]).replace('.', ",")
    }
}
/// 1234567 -> "1 234 567"
pub fn fmt_num(n: u64) -> String {
    let s = n.to_string();
    let mut o = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            o.push(' ');
        }
        o.push(c);
    }
    o
}
/// Polska odmiana: plural(5, "plik", "pliki", "plików") -> "plików"
pub fn plural<'a>(n: u64, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
    let (d, h) = (n % 10, n % 100);
    if n == 1 {
        one
    } else if (2..=4).contains(&d) && !(12..=14).contains(&h) {
        few
    } else {
        many
    }
}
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
    fn formats() {
        assert_eq!(fmt_size(0), "0 B");
        assert_eq!(fmt_size(1536), "1,5 KB");
        assert_eq!(fmt_size(20 << 30), "20,0 GB");
        assert_eq!(fmt_size((1 << 20) - 1), "1,0 MB");
        assert_eq!(fmt_num(1234567), "1 234 567");
        assert_eq!(plural(22, "plik", "pliki", "plików"), "pliki");
        assert_eq!(plural(12, "plik", "pliki", "plików"), "plików");
        assert!(inside("C:\\A\\b", "c:/a/") && !inside("C:\\Ab", "C:\\A") && inside("C:\\x", "C:\\"));
    }
}

/// Pomiar etapów: z PIXTREE_PERF=1 wypisuje czas od poprzedniego wywołania.
pub fn lap(t: &mut std::time::Instant, what: &str) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ON.get_or_init(|| std::env::var_os("PIXTREE_PERF").is_some()) {
        eprintln!("  etap {what:28} {:8.1} ms", t.elapsed().as_secs_f64() * 1e3)
    }
    *t = std::time::Instant::now();
}
