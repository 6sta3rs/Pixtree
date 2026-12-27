//! Aktualizacje z wydań na GitHubie (buduje je .github/workflows/release.yml po każdym wysłaniu zmian).
//! Pobiera systemowy curl.exe, bez logowania: repozytorium jest publiczne.
use std::{
    io::Write,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const API: &str = "https://api.github.com/repos/6sta3rs/Pixtree/";
const FILES: [&str; 2] = ["pixtree.exe", "pixtree-cli.exe"];
const NO_WINDOW: u32 = 0x0800_0000;

#[derive(serde::Deserialize)]
struct Asset {
    name: String,
    url: String,
    size: u64,
    digest: Option<String>,
}
pub struct Release {
    pub build: u32,
    files: Vec<Asset>,
}
#[derive(Default)]
pub enum State {
    #[default]
    Idle,
    Checking,
    Latest,
    Found(Release),
    /// (numer wersji, ile bajtów do pobrania)
    Installing(u32, u64),
    Ready(u32),
    Failed(String),
}

/// Numer tej wersji: liczba commitów, wpisana przy budowaniu (build.rs).
pub fn current() -> u32 {
    env!("PIXTREE_BUILD").parse().unwrap_or(0)
}
pub fn version(build: u32) -> String {
    format!("0.1.{build}")
}
pub fn dir() -> Result<PathBuf, String> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .ok_or_else(|| tr!("Nie wiem, gdzie leży program.", "Cannot tell where the program is.").into())
}

fn parse(json: &[u8]) -> Result<Release, String> {
    #[derive(serde::Deserialize)]
    struct Raw {
        tag_name: String,
        assets: Vec<Asset>,
    }
    let bad = || {
        tr!("Wydanie na GitHubie ma nieoczekiwaną postać.", "The GitHub release has an unexpected format.").to_string()
    };
    let mut raw: Raw = serde_json::from_slice(json).map_err(|_| bad())?;
    let build = raw.tag_name.rsplit('.').next().and_then(|n| n.parse().ok()).ok_or_else(bad)?;
    let mut files = vec![];
    for name in FILES {
        // tylko nasze nazwy, tylko z naszego repozytorium i tylko z sumą kontrolną
        let i = raw
            .assets
            .iter()
            .position(|a| {
                a.name == name
                    && a.url.starts_with(API)
                    && a.digest.as_deref().is_some_and(|d| d.starts_with("sha256:"))
            })
            .ok_or_else(bad)?;
        files.push(raw.assets.swap_remove(i));
    }
    Ok(Release { build, files })
}

fn run(mut c: Command, input: &str) -> std::io::Result<std::process::Output> {
    let mut child =
        c.creation_flags(NO_WINDOW).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    child.stdin.take().unwrap().write_all(input.as_bytes())?;
    child.wait_with_output()
}
/// Token z menedżera poświadczeń Gita, bez żadnych okienek.
fn token() -> Option<String> {
    let mut c = Command::new("git");
    c.args(["credential", "fill"]).env("GIT_TERMINAL_PROMPT", "0").env("GCM_INTERACTIVE", "never");
    let out = run(c, "protocol=https\nhost=github.com\n\n").ok()?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("password=").map(str::to_string))
        .filter(|t| !t.contains(['"', '\\']))
}
fn system(exe: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32").join(exe)
}
fn get(url: &str, accept: &str, to: Option<&Path>) -> Result<Vec<u8>, String> {
    let r = fetch(url, accept, None, to);
    // bez logowania GitHub liczy zapytania całej sieci razem (60 na godzinę); dopiero wtedy przydaje się token Gita
    let r = match &r {
        Err(e) if limited(e) => token().and_then(|t| fetch(url, accept, Some(&t), to).ok()).map_or(r, Ok),
        _ => r,
    };
    r.map_err(|e| explain(&e))
}
fn limited(e: &str) -> bool {
    e.contains("error: 403") || e.contains("error: 429")
}
/// Błąd curla po ludzku.
fn explain(e: &str) -> String {
    if limited(e) {
        tr!(
            "GitHub ogranicza teraz liczbę zapytań. Spróbuj ponownie za godzinę.",
            "GitHub is limiting requests right now. Try again in an hour."
        )
        .into()
    } else if e.contains("error: 404") {
        tr!("Na GitHubie nie ma jeszcze wydania.", "GitHub has no release yet.").into()
    } else {
        trf!("Nie połączyłem się z GitHubem. {e}", "Could not connect to GitHub. {e}")
    }
}
/// Jedno zapytanie; błąd to tekst curla.
fn fetch(url: &str, accept: &str, token: Option<&str>, to: Option<&Path>) -> Result<Vec<u8>, String> {
    // adres i token idą wejściem, nie linią poleceń, którą widzą inne programy;
    // przy przekierowaniu na inny serwer curl sam nie wysyła tokenu dalej
    let mut cfg = format!("url = \"{url}\"\nheader = \"Accept: {accept}\"\nuser-agent = \"pixtree\"\n");
    if let Some(t) = token {
        cfg += &format!("header = \"Authorization: Bearer {t}\"\n")
    }
    let mut c = Command::new(system("curl.exe"));
    c.args(["-q", "-sSfL", "--proto", "=https", "--connect-timeout", "15", "--max-time", "600", "-K", "-"]);
    if let Some(p) = to {
        c.arg("-o").arg(p);
    }
    let out = run(c, &cfg).map_err(|e| trf!("Nie mogę uruchomić curl: {e}", "Cannot run curl: {e}"))?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}
/// None: nic nowszego nie ma.
pub fn check() -> Result<Option<Release>, String> {
    let r = parse(&get(&format!("{API}releases/latest"), "application/vnd.github+json", None)?)?;
    Ok((r.build > current()).then_some(r))
}
fn sha256(p: &Path) -> Option<String> {
    let mut c = Command::new(system("certutil.exe"));
    c.arg("-hashfile").arg(p).arg("SHA256");
    let out = run(c, "").ok()?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.replace([' ', '\r'], "").to_lowercase())
        .find(|l| l.len() == 64 && l.bytes().all(|b| b.is_ascii_hexdigit()))
}
impl Release {
    pub fn size(&self) -> u64 {
        self.files.iter().map(|a| a.size).sum()
    }
}
/// Ile już pobrano: tyle, ile zajmują pliki `.new` obok programu.
pub fn downloaded() -> u64 {
    dir().map_or(0, |d| {
        FILES.iter().filter_map(|n| std::fs::metadata(d.join(format!("{n}.new"))).ok()).map(|m| m.len()).sum()
    })
}
/// Pobiera wszystko, sprawdza i dopiero wtedy podmienia pliki w `dir`.
pub fn install(r: &Release, dir: &Path) -> Result<(), String> {
    let new = |n: &str| dir.join(format!("{n}.new"));
    let done = r
        .files
        .iter()
        .try_for_each(|a| {
            let p = new(&a.name);
            get(&a.url, "application/octet-stream", Some(&p))?;
            let ok = std::fs::metadata(&p).is_ok_and(|m| m.len() == a.size)
                && sha256(&p).is_some_and(|h| a.digest.as_deref() == Some(&format!("sha256:{h}")));
            ok.then_some(()).ok_or_else(|| {
                trf!(
                    "{} pobrał się uszkodzony, nic nie zmieniłem.",
                    "{} was downloaded damaged, nothing was changed.",
                    a.name
                )
            })
        })
        .and_then(|()| swap(dir, &FILES));
    for n in FILES {
        let _ = std::fs::remove_file(new(n));
    }
    done
}
/// `n.new` wchodzi na miejsce `n`. Działający program można przemianować, nie można go nadpisać.
fn swap(dir: &Path, names: &[&str]) -> Result<(), String> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let mut done: Vec<(PathBuf, PathBuf)> = vec![];
    for n in names {
        let (cur, new, old) = (dir.join(n), dir.join(format!("{n}.new")), dir.join(format!("{n}.{stamp}.old")));
        let r = (if cur.exists() { std::fs::rename(&cur, &old) } else { Ok(()) })
            .and_then(|()| std::fs::rename(&new, &cur));
        if let Err(e) = r {
            let _ = std::fs::rename(&old, &cur);
            for (cur, old) in done {
                let _ = std::fs::rename(old, cur);
            }
            return Err(trf!("Nie podmieniłem {n}: {e}", "Could not replace {n}: {e}"));
        }
        done.push((cur, old));
    }
    Ok(())
}
/// Stare pliki po poprzedniej aktualizacji; te jeszcze uruchomione zostaną na następny raz.
pub fn cleanup() {
    let Ok(list) = dir().and_then(|d| std::fs::read_dir(d).map_err(|e| e.to_string())) else { return };
    for f in list.flatten() {
        let n = f.file_name().to_string_lossy().to_string();
        if n.starts_with("pixtree") && n.ends_with(".old") {
            let _ = std::fs::remove_file(f.path());
        }
    }
}
pub fn restart() -> Result<(), String> {
    Command::new(dir()?.join(FILES[0]))
        .env_remove("PIXTREE_SCRIPT")
        .spawn()
        .map(drop)
        .map_err(|e| trf!("Nie uruchomiłem nowej wersji: {e}", "Could not start the new version: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn release_and_swap() {
        let asset = |n: &str, host: &str| {
            format!(r#"{{"name":"{n}","url":"{host}releases/assets/1","size":1,"digest":"sha256:00"}}"#)
        };
        let json = |host: &str| {
            format!(
                r#"{{"tag_name":"v0.1.42","assets":[{},{}]}}"#,
                asset("pixtree-cli.exe", host),
                asset("pixtree.exe", host)
            )
        };
        assert_eq!(parse(json(API).as_bytes()).map(|r| r.build), Ok(42));
        assert!(parse(json("https://example.com/").as_bytes()).is_err(), "obcy adres");
        assert!(parse(br#"{"tag_name":"v0.1.42","assets":[]}"#).is_err(), "brak plików");

        // o token wolno prosić tylko przy limicie zapytań
        let e = |n: u32| format!("curl: (22) The requested URL returned error: {n}");
        assert!(limited(&e(403)) && limited(&e(429)) && !limited(&e(404)) && !limited("curl: (6) no host"));
        assert!(explain(&e(404)).contains("nie ma jeszcze wydania") && explain(&e(403)).contains("ogranicza"));

        let d = std::env::temp_dir().join(format!("pixtree-upd-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let read = |n: &str| std::fs::read_to_string(d.join(n)).unwrap();
        for (n, t) in [("a", "stary a"), ("b", "stary b"), ("a.new", "nowy a")] {
            std::fs::write(d.join(n), t).unwrap()
        }
        assert!(swap(&d, &["a", "b"]).is_err(), "b.new nie istnieje");
        assert_eq!((read("a"), read("b")), ("stary a".into(), "stary b".into()), "nieudana podmiana wraca do starych");
        for (n, t) in [("a.new", "nowy a"), ("b.new", "nowy b")] {
            std::fs::write(d.join(n), t).unwrap()
        }
        swap(&d, &["a", "b"]).unwrap();
        assert_eq!((read("a"), read("b")), ("nowy a".into(), "nowy b".into()));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
