//! Rozbiór zapytania i dopasowanie nazw.
use px_core::{tr, trf};

pub(super) fn lower<'a>(s: &str, b: &'a mut String) -> &'a str {
    b.clear();
    if s.is_ascii() {
        b.push_str(s);
        b.make_ascii_lowercase()
    } else {
        b.extend(s.chars().flat_map(char::to_lowercase))
    }
    b
}
pub(super) fn contains(h: &str, n: &str) -> bool {
    let (h, n) = (h.as_bytes(), n.as_bytes());
    h.len() >= n.len() && (0..=h.len() - n.len()).any(|i| h[i] == n[0] && h[i..i + n.len()] == *n)
}
/// `*` = cokolwiek, `?` = jeden znak
pub(super) fn glob(p: &str, s: &str) -> bool {
    let (p, s) = (p.as_bytes(), s.as_bytes());
    let next = |mut i: usize| {
        i += 1;
        while i < s.len() && s[i] & 0xC0 == 0x80 {
            i += 1
        }
        i
    };
    let (mut i, mut j, mut back) = (0, 0, None);
    while j < s.len() {
        match p.get(i) {
            Some(b'*') => {
                i += 1;
                back = Some((i, j))
            }
            Some(b'?') => {
                i += 1;
                j = next(j)
            }
            Some(&c) if c == s[j] => {
                i += 1;
                j += 1
            }
            _ => match back {
                Some((a, b)) => {
                    i = a;
                    j = next(b);
                    back = Some((a, j))
                }
                None => return false,
            },
        }
    }
    p[i..].iter().all(|&c| c == b'*')
}

pub(super) struct Query {
    pub(super) words: Vec<String>,
    pub(super) globs: Vec<String>,
    pub(super) exts: Vec<String>,
    pub(super) lo: u64,
    pub(super) hi: u64,
    pub(super) dir: Option<bool>,
}
fn bytes(s: &str) -> Option<u64> {
    let s = s.trim_start_matches('=').replace(',', ".");
    let (n, u) = s.split_at(s.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(s.len()));
    let k = match u {
        "" | "b" => 0,
        "k" | "kb" => 1,
        "m" | "mb" => 2,
        "g" | "gb" => 3,
        "t" | "tb" => 4,
        _ => return None,
    };
    Some((n.parse::<f64>().ok()? * 1024f64.powi(k)) as u64)
}
pub(super) fn parse(q: &str) -> Result<Query, String> {
    let mut r = Query { words: vec![], globs: vec![], exts: vec![], lo: 0, hi: u64::MAX, dir: None };
    let q = q.to_lowercase().replace('"', " ");
    let mut it = q.split_whitespace().peekable();
    while let Some(w) = it.next() {
        if let Some(n) = w.strip_prefix(['>', '<']) {
            let mut n = n.to_string();
            let digit = |c: char| c.is_ascii_digit();
            // "> 1 GB" = ">1GB"
            if n.trim_start_matches('=').is_empty() {
                if let Some(x) = it.next_if(|x| x.starts_with(digit)) {
                    n += x
                }
            }
            if n.ends_with(digit) {
                if let Some(x) = it.next_if(|x| matches!(*x, "b" | "kb" | "mb" | "gb" | "tb")) {
                    n += x
                }
            }
            let b = bytes(&n).ok_or_else(|| {
                trf!("Zły rozmiar „{w}”. Wpisz np. >1GB albo <10MB", "Bad size “{w}”. Type e.g. >1GB or <10MB")
            })?;
            let eq = n.starts_with('=') as u64;
            if w.starts_with('>') {
                r.lo = r.lo.max(b.saturating_add(1 - eq))
            } else {
                r.hi = r.hi.min(
                    b.saturating_add(eq)
                        .checked_sub(1)
                        .ok_or(tr!("Rozmiar musi być większy od zera", "The size must be greater than zero"))?,
                )
            }
            continue;
        }
        let w = match w.split_once(':') {
            None => w,
            Some(("ext", e)) => {
                let n = r.exts.len();
                r.exts.extend(
                    e.split([',', ';'])
                        .map(|e| e.trim_start_matches(['*', '.']))
                        .filter(|e| !e.is_empty())
                        .map(String::from),
                );
                if r.exts.len() == n {
                    return Err(tr!("Podaj rozszerzenie, np. ext:zip", "Give an extension, e.g. ext:zip").into());
                }
                continue;
            }
            Some((k @ ("dir" | "file"), x)) => {
                if r.dir.is_some_and(|d| d != (k == "dir")) {
                    return Err(tr!("Wybierz dir: albo file:, nie oba", "Use dir: or file:, not both").into());
                }
                r.dir = Some(k == "dir");
                x
            }
            Some((k, _)) if k.len() > 1 => {
                return Err(trf!(
                    "Nie znam „{k}:”. Użyj ext:, dir: albo file:",
                    "Unknown “{k}:”. Use ext:, dir: or file:"
                ))
            }
            _ => w,
        };
        if w.contains([':', '\\', '/']) {
            return Err(tr!("Wpisz samą nazwę, bez ścieżki", "Type a name only, without a path").into());
        }
        if w.contains(['*', '?']) {
            r.globs.push(w.into())
        } else if !w.is_empty() {
            r.words.push(w.into())
        }
    }
    Ok(r)
}
