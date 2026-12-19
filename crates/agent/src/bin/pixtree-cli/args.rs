//! Argumenty wiersza poleceń.
use px_core::trf;

pub(crate) struct Args {
    pub(crate) pos: Vec<String>,
    pub(crate) json: bool,
    pub(crate) n: Option<usize>,
    pub(crate) depth: usize,
    pub(crate) within: Option<String>,
    pub(crate) min: u64,
    pub(crate) fast: bool,
    pub(crate) save: bool,
    pub(crate) full: bool,
}
pub(crate) enum Fail {
    Usage(String),
    Error(String),
}
impl From<String> for Fail {
    fn from(s: String) -> Self {
        Fail::Error(s)
    }
}
pub(crate) type Res = Result<i32, Fail>;
pub(crate) fn usage<T>(s: impl Into<String>) -> Result<T, Fail> {
    Err(Fail::Usage(s.into()))
}

/// "1MB", "1,5 gb", "4096"
fn size_arg(s: &str) -> Option<u64> {
    let t = s.trim().to_uppercase().replace(',', ".");
    let i = t.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(t.len());
    let k = match t[i..].trim() {
        "" | "B" => 0,
        "KB" | "K" => 1,
        "MB" | "M" => 2,
        "GB" | "G" => 3,
        "TB" | "T" => 4,
        _ => return None,
    };
    Some((t[..i].parse::<f64>().ok()? * 1024f64.powi(k)) as u64)
}
pub(crate) fn args(v: Vec<String>, allowed: &[&str]) -> Result<Args, Fail> {
    let mut a = Args {
        pos: vec![],
        json: false,
        n: None,
        depth: 1,
        within: None,
        min: 1 << 20,
        fast: false,
        save: false,
        full: false,
    };
    let mut it = v.into_iter();
    while let Some(x) = it.next() {
        let key = match x.as_str() {
            "--fast" => "--szybki",
            "--save" => "--zapisz",
            "--depth" => "--glebokosc",
            "--in" => "--w",
            "--full" => "--pelny",
            k => k,
        }
        .to_string();
        if !key.starts_with('-') || key.len() < 2 {
            a.pos.push(x);
            continue;
        }
        if key != "--json" && !allowed.contains(&key.as_str()) {
            return usage(trf!("Nieznana opcja: {x}", "Unknown option: {x}"));
        }
        let mut val =
            || it.next().ok_or_else(|| Fail::Usage(trf!("Opcja {x} wymaga wartości", "Option {x} needs a value")));
        let num = |s: String| {
            s.parse::<usize>().ok().filter(|n| *n > 0).ok_or_else(|| {
                Fail::Usage(trf!(
                    "Opcja {x} wymaga liczby większej od zera",
                    "Option {x} needs a number greater than zero"
                ))
            })
        };
        match key.as_str() {
            "--json" => a.json = true,
            "-n" => a.n = Some(num(val()?)?),
            "--glebokosc" => a.depth = num(val()?)?,
            "--w" => a.within = Some(val()?),
            "--min" => {
                let s = val()?;
                a.min = size_arg(&s)
                    .ok_or_else(|| Fail::Usage(trf!("Nie rozumiem rozmiaru: {s}", "Cannot read the size: {s}")))?
            }
            "--szybki" => a.fast = true,
            "--zapisz" => a.save = true,
            _ => a.full = true,
        }
    }
    Ok(a)
}

/// Ścieżka użytkownika jako pełna, bez wymagania, żeby istniała. "C:" to cały dysk, nie bieżący folder na nim.
pub(crate) fn full(p: &str) -> Result<String, Fail> {
    let p = if p.len() == 2 && p.ends_with(':') { format!("{p}\\") } else { p.into() };
    let s = std::path::absolute(&p).map_err(|e| format!("{p}: {e}"))?.to_string_lossy().into_owned();
    Ok(if px_core::norm(&s).len() == 2 { s.to_uppercase() } else { s.trim_end_matches('\\').into() })
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn sizes_and_args() {
        assert_eq!(
            (size_arg("1MB"), size_arg("1,5 kb"), size_arg("7"), size_arg("x"), size_arg("1 łoś")),
            (Some(1 << 20), Some(1536), Some(7), None, None)
        );
        let a = args(["x", "-n", "5", "--depth", "2"].map(String::from).into(), &["-n", "--glebokosc"]).ok().unwrap();
        assert_eq!((a.pos.len(), a.n, a.depth), (1, Some(5), 2));
        assert!(args(vec!["-n".into()], &["-n"]).is_err() && args(vec!["--zle".into()], &[]).is_err());
        assert_eq!(full("c:").ok().unwrap(), "C:\\");
    }
}
