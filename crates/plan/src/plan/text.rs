//! Zapis planu w pliku: czytanie i pisanie.
use super::{KINDS, STATUS};
use crate::{path::*, sys, Kind, Op, Plan};
use px_core::{norm, tr, trf};
use std::{collections::HashSet, fs, path::Path};

/// (tekst, czy w cudzysłowie)
fn tokens(line: &str) -> Result<Vec<(String, bool)>, String> {
    let (mut v, mut s) = (vec![], line.trim());
    while !s.is_empty() {
        let at = if s.starts_with("@\"") { "@" } else { "" };
        if let Some(r) = s[at.len()..].strip_prefix('"') {
            let e = r.find('"').ok_or(tr!("brakuje końcowego cudzysłowu", "missing closing quote"))?;
            v.push((format!("{at}{}", &r[..e]), true));
            s = &r[e + 1..];
            if !s.is_empty() && !s.starts_with(char::is_whitespace) {
                return Err(tr!("po cudzysłowie brakuje odstępu", "missing space after a quote").into());
            }
        } else {
            let e = s.find(char::is_whitespace).unwrap_or(s.len());
            if s[..e].contains('"') {
                return Err(tr!("cudzysłów w środku ścieżki", "quote inside a path").into());
            }
            v.push((s[..e].to_string(), false));
            s = &s[e..];
        }
        s = s.trim_start();
    }
    Ok(v)
}
/// Pełna ścieżka z zapisu w planie; `dst`: w celu "D/Projekty/x" oznacza "D:\Projekty\x" (zapis z filemap).
fn resolve(t: &str, base: &str, dst: bool) -> Result<String, String> {
    let s = t.replace('/', "\\");
    let b = s.as_bytes();
    if b.get(1) == Some(&b':') || s.starts_with(r"\\") {
        return clean(&s);
    }
    if s.starts_with('\\') {
        return Err(trf!("ścieżka bez litery dysku: {t}", "path without a drive letter: {t}"));
    }
    if dst && b.get(1) == Some(&b'\\') && sys::drive_exists(b[0] as char) {
        return clean(&format!("{}:{}", b[0] as char, &s[1..]));
    }
    if s.is_empty() {
        return Err(tr!("pusta ścieżka", "empty path").into());
    }
    clean(&format!("{base}\\{s}"))
}
fn parse_line(line: &str, base: &str, plan: &mut Plan) -> Result<(), String> {
    let (act, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    let rest = rest.trim();
    if act == "task" {
        let (id, t) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        if id.is_empty() {
            return Err(tr!("brakuje nazwy zadania", "missing task name").into());
        }
        let (w, r) = t.trim().split_once(char::is_whitespace).unwrap_or((t.trim(), ""));
        let title = if STATUS.contains(&w) { r } else { t }.trim().to_string();
        plan.tasks.retain(|x| x.0 != id);
        plan.tasks.push((id.into(), title));
        return Ok(());
    }
    let kind = KINDS
        .iter()
        .find(|k| k.0 == act)
        .ok_or_else(|| trf!("nieznana operacja „{act}”", "unknown operation “{act}”"))?
        .1;
    let mut w = tokens(rest)?;
    let task = if w.len() > 1 && w.last().is_some_and(|t| t.0.starts_with('@')) {
        w.pop().unwrap().0[1..].to_string()
    } else {
        String::new()
    };
    let two = !matches!(kind, Kind::Delete | Kind::NewDir);
    let ok = if two { w.len() == 3 && w[1] == ("->".to_string(), false) } else { w.len() == 1 };
    if !ok {
        return Err(trf!(
            "oczekiwano: {act} \"ścieżka\"{} (ścieżka ze spacją musi być w cudzysłowie)",
            "expected: {act} \"path\"{} (a path with spaces must be quoted)",
            if two { tr!(" -> \"cel\"", " -> \"target\"") } else { "" }
        ));
    }
    let a = &w[0].0;
    // w filemap `add plik.md` oznaczało nowy plik; pixtree tworzy tylko foldery, więc taki krok pomija
    if kind == Kind::NewDir
        && !w[0].1
        && !a.contains(':')
        && !a.ends_with(['/', '\\'])
        && name(&a.replace('/', "\\")).contains('.')
    {
        return Ok(());
    }
    let src = resolve(a, base, false)?;
    let dst = if two { resolve(&w[2].0, base, true)? } else { String::new() };
    plan.ops.push(Op { kind, src, dst, task });
    Ok(())
}

impl Plan {
    pub fn parse(text: &str, base: &Path) -> Result<Plan, String> {
        let b = std::path::absolute(base)
            .map_err(|_| tr!("Zły folder bazowy planu", "Bad base folder of the plan").to_string())?;
        let b = show(&b);
        let mut p = Plan::default();
        for (i, l) in text.trim_start_matches('\u{feff}').lines().enumerate() {
            let l = l.trim();
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            parse_line(l, &b, &mut p).map_err(|e| trf!("Linia {}: {e}", "Line {}: {e}", i + 1))?;
        }
        // ten sam wiersz dwa razy to jedna zmiana, a nie dwie sprzeczne
        let mut seen = HashSet::new();
        p.ops.retain(|o| seen.insert((o.kind as u8, norm(&o.src), norm(&o.dst))));
        Ok(p)
    }
    pub fn to_text(&self) -> String {
        let one = |s: &str| s.split(['\n', '\r']).collect::<Vec<_>>().join(" ").trim().to_string();
        let mut o = String::new();
        for (id, t) in &self.tasks {
            let t = one(t);
            let guard = if STATUS.contains(&t.split_whitespace().next().unwrap_or("")) { "open " } else { "" };
            o += format!("task {} {guard}{t}", id.split_whitespace().collect::<Vec<_>>().join("_")).trim_end();
            o.push('\n');
        }
        for p in &self.ops {
            let act = KINDS.iter().find(|k| k.1 == p.kind).unwrap().0;
            o += &match p.kind {
                Kind::Delete => format!("{act} \"{}\"", p.src),
                Kind::NewDir => format!("{act} \"{}\\\"", p.src.trim_end_matches('\\')),
                _ => format!("{act} \"{}\" -> \"{}\"", p.src, p.dst),
            };
            let t = p.task.split_whitespace().collect::<Vec<_>>().join("_").replace('"', "");
            if !t.is_empty() {
                o += &format!(" @{t}")
            }
            o.push('\n');
        }
        o
    }
    pub fn load(p: &Path) -> Result<Plan, String> {
        let b = fs::read(p).map_err(|e| {
            trf!(
                "Nie mogę odczytać planu {}: {}",
                "Cannot read the plan {}: {}",
                p.display(),
                crate::run::why(&e, &p.to_string_lossy())
            )
        })?;
        let bad = |_| tr!("Plan musi być zapisany w UTF-8", "The plan must be saved as UTF-8").to_string();
        let t = match b.strip_prefix(&[0xff, 0xfe]) {
            // PowerShell 5 zapisuje w UTF-16
            Some(u) => {
                String::from_utf16(&u.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
                    .map_err(|_| bad(()))?
            }
            _ => String::from_utf8(b).map_err(|_| bad(()))?,
        };
        Plan::parse(&t, p.parent().unwrap_or(Path::new(".")))
    }
    pub fn save(&self, p: &Path) -> Result<(), String> {
        let tmp = p.with_extension("plan-tmp");
        if let Some(d) = p.parent() {
            let _ = fs::create_dir_all(d);
        }
        fs::write(&tmp, self.to_text()).and_then(|_| fs::rename(&tmp, p)).map_err(|e| {
            trf!("Nie mogę zapisać planu: {}", "Cannot save the plan: {}", crate::run::why(&e, &p.to_string_lossy()))
        })
    }
}
