//! Ścieżki: sprawdzanie zapisu, postać rzeczywista (dowiązania, nazwy 8.3) i miejsca chronione.
use px_core::{inside, norm};
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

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
        return Err("pusta ścieżka".into());
    }
    if s.starts_with(r"\\") {
        return Err(format!("ścieżki sieciowe nie są obsługiwane: {p}"));
    }
    if b.len() < 2 || b[1] != b':' || !b[0].is_ascii_alphabetic() {
        return Err(format!("to nie jest pełna ścieżka: {p}"));
    }
    if b.len() > 2 && b[2] != b'\\' {
        return Err(format!("po literze dysku brakuje „\\”: {p}"));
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
        return Err("ścieżka jest za długa".into());
    }
    Ok(o)
}
fn check_name(c: &str) -> Result<(), &'static str> {
    if c == ".." {
        return Err("„..” jest niedozwolone");
    }
    if c.contains(['*', '?']) {
        return Err("znaki * i ? są niedozwolone");
    }
    if c.chars().any(|x| x < ' ' || "<>:\"|".contains(x)) {
        return Err("niedozwolony znak w nazwie");
    }
    if c.ends_with(['.', ' ']) {
        return Err("nazwa kończy się kropką albo spacją");
    }
    if c.encode_utf16().count() > 255 {
        return Err("nazwa jest za długa");
    }
    let stem = c.split('.').next().unwrap_or("").trim_end().to_uppercase();
    let port = |s: &str| {
        stem.strip_prefix(s).is_some_and(|n| {
            let mut n = n.chars();
            matches!((n.next(), n.next()), (Some('0'..='9' | '¹' | '²' | '³'), None))
        })
    };
    if ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str()) || port("COM") || port("LPT") {
        return Err("nazwa zarezerwowana przez system");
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
/// Klucz do porównań: jak `real`, ale samo dowiązanie zostaje sobą (działamy na nim, nie na jego celu).
pub fn key(p: &str) -> String {
    let link = std::fs::symlink_metadata(vp(p)).is_ok_and(|m| m.is_symlink());
    norm(&match parent(p) {
        Some(q) if link => format!("{}\\{}", real(q).trim_end_matches('\\'), name(p)),
        _ => real(p),
    })
}
/// Wszystkie foldery nad kluczem, od najbliższego.
pub fn ups(k: &str) -> impl Iterator<Item = &str> {
    k.rmatch_indices('\\').map(move |(i, _)| &k[..i])
}

static EXTRA: RwLock<Vec<String>> = RwLock::new(Vec::new());
/// Miejsca chronione wybrane przez użytkownika; obowiązują przy sprawdzaniu i przy każdej operacji.
pub fn set_protected(list: Vec<String>) {
    *EXTRA.write().unwrap_or_else(|e| e.into_inner()) = list
}

struct Pt {
    path: String,
    deep: bool,
    why: &'static str,
}
fn points() -> &'static [Pt] {
    static P: OnceLock<Vec<Pt>> = OnceLock::new();
    P.get_or_init(|| {
        let env = |k: &str| std::env::var(k).ok().filter(|v| v.len() > 3);
        let mut v = vec![];
        let mut add = |p: String, deep, why| {
            let r = norm(&real(&p));
            let p = norm(&p);
            if r != p {
                v.push(Pt { path: r, deep, why })
            }
            v.push(Pt { path: p, deep, why });
        };
        let sys = env("SystemRoot").unwrap_or(r"C:\Windows".into());
        let d = &sys[..2];
        add(sys.clone(), true, "folder systemu Windows");
        for p in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
            .iter()
            .filter_map(|k| env(k))
            .chain([format!(r"{d}\Program Files"), format!(r"{d}\Program Files (x86)")])
        {
            add(p, true, "programy zainstalowane w systemie")
        }
        for p in ["Recovery", "Boot", "EFI", "bootmgr", "BOOTNXT"] {
            add(format!(r"{d}\{p}"), true, "pliki startowe systemu")
        }
        add(env("ProgramData").unwrap_or(format!(r"{d}\ProgramData")), false, "wspólne dane programów");
        add(format!(r"{d}\Users"), false, "folder wszystkich użytkowników");
        let home = env("USERPROFILE");
        if let Some(h) = &home {
            add(h.clone(), false, "folder użytkownika")
        }
        for p in
            [env("LOCALAPPDATA"), env("APPDATA"), home.map(|h| format!(r"{h}\AppData\LocalLow"))].into_iter().flatten()
        {
            if let Some(q) = parent(&p) {
                add(q.to_string(), false, "dane programów użytkownika")
            }
            add(p, false, "dane programów użytkownika");
        }
        if let Ok(e) = std::env::current_exe() {
            add(show(&e), false, "działający program pixtree")
        }
        // dysk maszyny Dockera: domyślne miejsce i to wybrane w ustawieniach
        let mut dock: Vec<String> = env("LOCALAPPDATA").map(|l| format!(r"{l}\Docker\wsl")).into_iter().collect();
        for f in ["settings-store.json", "settings.json"] {
            let j = env("APPDATA")
                .and_then(|a| std::fs::read(format!(r"{a}\Docker\{f}")).ok())
                .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
            if let Some(s) = j
                .as_ref()
                .and_then(|j| j.get("CustomWslDistroDir").or(j.get("customWslDistroDir")))
                .and_then(|s| s.as_str())
                .filter(|s| s.len() > 3)
            {
                dock.push(s.into())
            }
        }
        let mut n = 0;
        while let Some(d) = dock.pop() {
            n += 1;
            if n > 200 {
                break;
            }
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let p = show(&e.path());
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    dock.push(p)
                } else if p.to_lowercase().ends_with(".vhdx") {
                    add(p, false, "dysk z danymi Dockera")
                }
            }
        }
        v
    })
}

/// Zapis "po windowsowemu": kropki i spacje na końcu nazw znikają, `..` się zwija.
fn loose(p: &str) -> String {
    let s = p.trim().replace('/', "\\");
    let s = s.strip_prefix(r"\\?\").or(s.strip_prefix(r"\\.\")).or(s.strip_prefix(r"\??\")).unwrap_or(&s);
    let (pre, body) = if s.starts_with(r"\\") { (r"\\", &s[2..]) } else { ("", s) };
    let mut v: Vec<&str> = vec![];
    for c in body.split('\\') {
        if c == ".." {
            if v.len() > 1 {
                v.pop();
            }
            continue;
        }
        let c = c.trim_end_matches(['.', ' ']);
        if !c.is_empty() {
            v.push(c)
        }
    }
    format!("{pre}{}", v.join("\\"))
}
fn check(f: &str, extra: &[String]) -> Option<String> {
    let b = f.as_bytes();
    if b.len() < 2 || b[1] != b':' || f.contains("..") && f.split('\\').any(|c| c == "..") {
        return Some("nieobsługiwany zapis ścieżki".into());
    }
    if f.len() <= 3 {
        return Some("cały dysk".into());
    }
    if f[2..].contains(':') {
        return Some("nieobsługiwany zapis ścieżki".into());
    }
    let c: Vec<&str> = f[3..].split('\\').collect();
    match c[0] {
        "$recycle.bin" | "recycler" => return Some("Kosz systemu".into()),
        "$ntfs" | "$orphans" => return Some("wewnętrzne dane systemu plików".into()),
        "system volume information" => return Some("dane systemu na dysku".into()),
        "pagefile.sys" | "hiberfil.sys" | "swapfile.sys" if c.len() == 1 => return Some("plik systemu Windows".into()),
        _ => {}
    }
    if ["docker_data.vhdx", "ext4.vhdx"].contains(c.last()?) {
        return Some("dysk z danymi Dockera lub WSL".into());
    }
    if c[0] == "users" && f[..1].eq_ignore_ascii_case(&std::env::var("SystemDrive").unwrap_or("C:".into())[..1]) {
        if c.len() == 2 {
            return Some("folder użytkownika".into());
        }
        if c.len() == 3 && (c[2] == "appdata" || c[2].starts_with("ntuser."))
            || c.len() == 4 && c[2] == "appdata" && ["local", "roaming", "locallow"].contains(&c[3])
        {
            return Some("dane programów użytkownika".into());
        }
    }
    for p in points() {
        if f == p.path || p.deep && inside(f, &p.path) {
            return Some(p.why.into());
        }
        if inside(&p.path, f) {
            return Some(format!("w środku jest: {} ({})", p.why, p.path));
        }
    }
    for e in extra {
        if inside(f, e) {
            return Some("miejsce chronione w ustawieniach".into());
        }
        if inside(e, f) {
            return Some(format!("w środku jest miejsce chronione w ustawieniach ({e})"));
        }
    }
    None
}
/// Powód, dla którego ścieżki nie wolno usuwać ani przenosić (system, pliki programu).
pub fn protected(path: &str, extra: &[String]) -> Option<String> {
    let lit = loose(path);
    if lit.is_empty() {
        return Some("pusta ścieżka".into());
    }
    let ex: Vec<String> = extra
        .iter()
        .chain(EXTRA.read().unwrap_or_else(|e| e.into_inner()).iter())
        .map(|e| loose(e))
        .filter(|e| !e.is_empty())
        .flat_map(|e| [norm(&real(&e)), norm(&e)])
        .collect();
    if let Some(r) = check(&norm(&lit), &ex) {
        return Some(r);
    }
    let r = norm(&real(&lit));
    // \\komputer\c$\x to zwykle ten sam dysk C:
    let r = match r.strip_prefix(r"\\") {
        Some(u) => {
            let v: Vec<&str> = u.splitn(3, '\\').collect();
            match v[..] {
                [_, s, rest] if s.len() == 2 && s.ends_with('$') => format!("{}:\\{rest}", &s[..1]),
                [_, _, _] => return None,
                _ => return Some("cały dysk sieciowy".into()),
            }
        }
        _ => r,
    };
    check(&r, &ex)
}
