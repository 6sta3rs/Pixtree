//! Miejsca chronione: system, programy, dane użytkownika i lista z ustawień.
use super::{parent, real, show};
use crate::sys::wsl_disks;
use px_core::{inside, norm, tr, trf};
use std::sync::{OnceLock, RwLock};

static EXTRA: RwLock<Vec<String>> = RwLock::new(Vec::new());
/// Miejsca chronione wybrane przez użytkownika; obowiązują przy sprawdzaniu i przy każdej operacji.
pub fn set_protected(list: Vec<String>) {
    *EXTRA.write().unwrap_or_else(|e| e.into_inner()) = list
}

struct Pt {
    path: String,
    deep: bool,
    /// funkcja, bo lista powstaje raz, a język może się zmienić później
    why: fn() -> &'static str,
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
        add(sys.clone(), true, || tr!("folder systemu Windows", "Windows system folder"));
        for p in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
            .iter()
            .filter_map(|k| env(k))
            .chain([format!(r"{d}\Program Files"), format!(r"{d}\Program Files (x86)")])
        {
            add(p, true, || tr!("programy zainstalowane w systemie", "installed programs"))
        }
        for p in ["Recovery", "Boot", "EFI", "bootmgr", "BOOTNXT"] {
            add(format!(r"{d}\{p}"), true, || tr!("pliki startowe systemu", "system boot files"))
        }
        add(env("ProgramData").unwrap_or(format!(r"{d}\ProgramData")), false, || {
            tr!("wspólne dane programów", "shared program data")
        });
        add(format!(r"{d}\Users"), false, || tr!("folder wszystkich użytkowników", "folder of all users"));
        let home = env("USERPROFILE");
        if let Some(h) = &home {
            add(h.clone(), false, || tr!("folder użytkownika", "user folder"))
        }
        for p in
            [env("LOCALAPPDATA"), env("APPDATA"), home.map(|h| format!(r"{h}\AppData\LocalLow"))].into_iter().flatten()
        {
            if let Some(q) = parent(&p) {
                add(q.to_string(), false, || tr!("dane programów użytkownika", "user's program data"))
            }
            add(p, false, || tr!("dane programów użytkownika", "user's program data"));
        }
        if let Ok(e) = std::env::current_exe() {
            add(show(&e), false, || tr!("działający program pixtree", "the running pixtree program"))
        }
        for (dir, disk) in wsl_disks() {
            for p in [dir, disk] {
                add(p, false, || tr!("dysk z danymi WSL", "WSL data disk"))
            }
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
                    add(p, false, || tr!("dysk z danymi Dockera", "Docker data disk"))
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
        return Some(tr!("nieobsługiwany zapis ścieżki", "unsupported path form").into());
    }
    if f.len() <= 3 {
        return Some(tr!("cały dysk", "whole drive").into());
    }
    if f[2..].contains(':') {
        return Some(tr!("nieobsługiwany zapis ścieżki", "unsupported path form").into());
    }
    let c: Vec<&str> = f[3..].split('\\').collect();
    match c[0] {
        "$recycle.bin" | "recycler" => return Some(tr!("Kosz systemu", "Recycle Bin").into()),
        "$ntfs" | "$orphans" => return Some(tr!("wewnętrzne dane systemu plików", "internal file system data").into()),
        "system volume information" => return Some(tr!("dane systemu na dysku", "system data on the drive").into()),
        "pagefile.sys" | "hiberfil.sys" | "swapfile.sys" if c.len() == 1 => {
            return Some(tr!("plik systemu Windows", "Windows system file").into())
        }
        _ => {}
    }
    if ["docker_data.vhdx", "ext4.vhdx"].contains(c.last()?) {
        return Some(tr!("dysk z danymi Dockera lub WSL", "Docker or WSL data disk").into());
    }
    if c[0] == "users" && f[..1].eq_ignore_ascii_case(&std::env::var("SystemDrive").unwrap_or("C:".into())[..1]) {
        if c.len() == 2 {
            return Some(tr!("folder użytkownika", "user folder").into());
        }
        if c.len() == 3 && (c[2] == "appdata" || c[2].starts_with("ntuser."))
            || c.len() == 4 && c[2] == "appdata" && ["local", "roaming", "locallow"].contains(&c[3])
        {
            return Some(tr!("dane programów użytkownika", "user's program data").into());
        }
    }
    for p in points() {
        if f == p.path || p.deep && inside(f, &p.path) {
            return Some((p.why)().into());
        }
        if inside(&p.path, f) {
            return Some(trf!("w środku jest: {} ({})", "it contains: {} ({})", (p.why)(), p.path));
        }
    }
    for e in extra {
        if inside(f, e) {
            return Some(tr!("miejsce chronione w ustawieniach", "protected in settings").into());
        }
        if inside(e, f) {
            return Some(trf!(
                "w środku jest miejsce chronione w ustawieniach ({e})",
                "it contains a place protected in settings ({e})"
            ));
        }
    }
    None
}
/// Powód, dla którego ścieżki nie wolno usuwać ani przenosić (system, pliki programu).
pub fn protected(path: &str, extra: &[String]) -> Option<String> {
    let lit = loose(path);
    if lit.is_empty() {
        return Some(tr!("pusta ścieżka", "empty path").into());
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
                _ => return Some(tr!("cały dysk sieciowy", "whole network drive").into()),
            }
        }
        _ => r,
    };
    check(&r, &ex)
}
