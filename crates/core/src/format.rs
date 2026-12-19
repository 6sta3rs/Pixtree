//! Rozmiary, liczby i odmiana w języku okna. Polski: "55,0 GB", "1 234"; angielski: "55.0 GB", "1,234".
use crate::lang;

/// 21474836480 -> "20,0 GB"
pub fn fmt_size(b: u64) -> String {
    size_in(b, lang::en())
}
fn size_in(b: u64, en: bool) -> String {
    let (mut v, mut i) = (b as f64, 0);
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    while v >= 1023.95 && i < 4 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{b} B")
    } else {
        dec_in(format!("{v:.1} {}", U[i]), en)
    }
}
/// 1234567 -> "1 234 567"
pub fn fmt_num(n: u64) -> String {
    num_in(n, lang::en())
}
fn num_in(n: u64, en: bool) -> String {
    let s = n.to_string();
    let mut o = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            o.push(if en { ',' } else { ' ' });
        }
        o.push(c);
    }
    o
}
/// Gotowa liczba z kropką ("1.5") z separatorem dziesiętnym bieżącego języka.
pub fn fmt_dec(s: String) -> String {
    dec_in(s, lang::en())
}
fn dec_in(s: String, en: bool) -> String {
    if en {
        s
    } else {
        s.replace('.', ",")
    }
}
/// Polska odmiana: plural(5, "plik", "pliki", "plików") -> "plików". Dla obu języków naraz: `trn!`.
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
        assert_eq!(crate::trn!(2, "dysk", "dyski", "dysków"; "disk", "disks"), "dyski");
    }
    #[test]
    fn english_side() {
        assert_eq!(size_in(20 << 30, true), "20.0 GB");
        assert_eq!(num_in(1234567, true), "1,234,567");
        assert_eq!((dec_in("0.5".into(), true), dec_in("0.5".into(), false)), ("0.5".into(), "0,5".into()));
    }
}
