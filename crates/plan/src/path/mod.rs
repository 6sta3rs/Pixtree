//! Ścieżki: sprawdzanie zapisu, postać rzeczywista (dowiązania, nazwy 8.3) i miejsca chronione.
mod protect;
pub use protect::{protected, set_protected};

use px_core::{norm, tr, trf};
use std::path::{Path, PathBuf};

/// Postać dla Win32 bez limitu 260 znaków i bez "poprawiania" nazw.
pub fn vp(p: &str) -> PathBuf {
    if p.len() == 2 && p.ends_with(':') {
        return format!(r"\\?\{p}\").into();
    }
    if p.starts_with(r"\\") {
        p.into()
    } else {
        format!(r"\\?\{p}").into()
    }
}
/// Ścieżka do pokazania: bez `\\?\`.
pub fn show(p: &Path) -> String {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\UNC\") {
        Some(r) => format!(r"\\{r}"),
        _ => s.strip_prefix(r"\\?\").unwrap_or(&s).to_string(),
    }
}
pub fn name(p: &str) -> &str {
    p.rsplit('\\').next().unwrap_or(p)
}
pub fn parent(p: &str) -> Option<&str> {
    let i = p.trim_end_matches('\\').rfind('\\')?;
    Some(if i == 2 { &p[..3] } else { &p[..i] })
}

/// Pełna, jednoznaczna ścieżka `X:\a\b` (bez końcowego `\` poza samym dyskiem) albo powód odrzucenia.
pub fn clean(p: &str) -> Result<String, String> {
    let s = p.replace('/', "\\");
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    let b = s.as_bytes();
    if s.is_empty() {
        return Err(tr!("pusta ścieżka", "empty path").into());
    }
    if s.starts_with(r"\\") {
        return Err(trf!("ścieżki sieciowe nie są obsługiwane: {p}", "network paths are not supported: {p}"));
    }
    if b.len() < 2 || b[1] != b':' || !b[0].is_ascii_alphabetic() {
        return Err(trf!("to nie jest pełna ścieżka: {p}", "not a full path: {p}"));
    }
    if b.len() > 2 && b[2] != b'\\' {
        return Err(trf!("po literze dysku brakuje „\\”: {p}", "missing “\\” after the drive letter: {p}"));
    }
    let mut o = s[..2].to_string();
    for c in s[2..].split('\\').filter(|c| !c.is_empty() && *c != ".") {
        check_name(c).map_err(|e| format!("{e}: {p}"))?;
        o.push('\\');
        o.push_str(c);
    }
    if o.len() == 2 {
        o.push('\\')
    }
    if o.encode_utf16().count() > 32_000 {
        return Err(tr!("ścieżka jest za długa", "the path is too long").into());
    }
    Ok(o)
}
pub(crate) fn check_name(c: &str) -> Result<(), &'static str> {
    if c == ".." {
        return Err(tr!("„..” jest niedozwolone", "“..” is not allowed"));
    }
    if c.contains(['*', '?']) {
        return Err(tr!("znaki * i ? są niedozwolone", "the characters * and ? are not allowed"));
    }
    if c.chars().any(|x| x < ' ' || "<>:\"|".contains(x)) {
        return Err(tr!("niedozwolony znak w nazwie", "illegal character in a name"));
    }
    if c.ends_with(['.', ' ']) {
        return Err(tr!("nazwa kończy się kropką albo spacją", "a name ends with a dot or a space"));
    }
    if c.encode_utf16().count() > 255 {
        return Err(tr!("nazwa jest za długa", "a name is too long"));
    }
    let stem = c.split('.').next().unwrap_or("").trim_end().to_uppercase();
    let port = |s: &str| {
        stem.strip_prefix(s).is_some_and(|n| {
            let mut n = n.chars();
            matches!((n.next(), n.next()), (Some('0'..='9' | '¹' | '²' | '³'), None))
        })
    };
    if ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str()) || port("COM") || port("LPT") {
        return Err(tr!("nazwa zarezerwowana przez system", "name reserved by Windows"));
    }
    Ok(())
}

/// Rozwija dowiązania i nazwy 8.3 w istniejącej części ścieżki.
pub fn real(p: &str) -> String {
    let (mut a, mut tail) = (Path::new(p), Vec::<String>::new());
    loop {
        if let Ok(c) = std::fs::canonicalize(vp(&a.to_string_lossy())) {
            let mut s = show(&c);
            for t in tail.iter().rev() {
                if !s.ends_with('\\') {
                    s.push('\\')
                }
                s.push_str(t)
            }
            return s;
        }
        match (a.file_name(), a.parent()) {
            (Some(n), Some(q)) => {
                tail.push(n.to_string_lossy().into_owned());
                a = q
            }
            _ => return p.to_string(),
        }
    }
}
/// Jak `real`, ale samo dowiązanie zostaje sobą (działamy na nim, nie na jego celu).
pub fn own(p: &str) -> String {
    let link = std::fs::symlink_metadata(vp(p)).is_ok_and(|m| m.is_symlink());
    match parent(p) {
        Some(q) if link => format!("{}\\{}", real(q).trim_end_matches('\\'), name(p)),
        _ => real(p),
    }
}
/// Klucz do porównań: dwie ścieżki do tego samego elementu dają to samo.
pub fn key(p: &str) -> String {
    norm(&own(p))
}
/// Wszystkie foldery nad kluczem, od najbliższego.
pub fn ups(k: &str) -> impl Iterator<Item = &str> {
    k.rmatch_indices('\\').map(move |(i, _)| &k[..i])
}
