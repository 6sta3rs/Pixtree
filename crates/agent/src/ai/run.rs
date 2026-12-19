//! Uruchamianie programów AI (claude, codex, gemini) i zapytania HTTP przez systemowy curl.exe.
use px_core::trf;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

const NO_WINDOW: u32 = 0x0800_0000;

/// Pełna ścieżka programu z PATH (np. codex.cmd z npm) albo None.
pub fn which(name: &str) -> Option<String> {
    let out = Command::new("where.exe").arg(name).creation_flags(NO_WINDOW).output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    let all: Vec<&str> = s.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    // npm kładzie obok siebie skrypt bez rozszerzenia i .cmd; uruchomić da się tylko .exe albo .cmd
    all.iter()
        .find(|l| l.to_lowercase().ends_with(".exe"))
        .or(all.iter().find(|l| l.to_lowercase().ends_with(".cmd")))
        .map(|s| s.to_string())
}
/// Program z tekstem na wejściu; zwraca wyjście albo błąd z końcówką stderr.
pub fn exec(exe: &str, args: &[String], input: &str) -> Result<String, String> {
    let mut c = if exe.to_lowercase().ends_with(".cmd") {
        let mut c = Command::new("cmd.exe");
        c.arg("/C").arg(exe);
        c
    } else {
        Command::new(exe)
    };
    c.args(args).creation_flags(NO_WINDOW).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut ch = c.spawn().map_err(|e| trf!("Nie mogę uruchomić {exe}: {e}", "Cannot run {exe}: {e}"))?;
    ch.stdin.take().unwrap().write_all(input.as_bytes()).map_err(|e| e.to_string())?;
    let out = ch.wait_with_output().map_err(|e| e.to_string())?;
    let so = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() {
        return Ok(so);
    }
    let se = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let e = if se.is_empty() { so } else { se };
    Err(e.chars().rev().take(400).collect::<String>().chars().rev().collect())
}
fn curl() -> String {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    format!("{root}\\System32\\curl.exe")
}
/// GET albo POST z JSON-em. Adres i nagłówki (z kluczem) idą wejściem curla, a nie linią poleceń.
pub fn http(url: &str, headers: &[String], body: Option<&str>, secs: u32) -> Result<String, String> {
    let mut cfg = format!("url = \"{url}\"\nuser-agent = \"pixtree\"\n");
    for h in headers {
        cfg += &format!("header = \"{}\"\n", h.replace('"', ""));
    }
    let tmp = std::env::temp_dir().join(format!("pixtree-ai-{}.json", crate::new_id()));
    if let Some(b) = body {
        std::fs::write(&tmp, b).map_err(|e| e.to_string())?;
        cfg += &format!(
            "header = \"Content-Type: application/json\"\ndata-binary = \"@{}\"\n",
            tmp.display().to_string().replace('\\', "/")
        );
    }
    let args: Vec<String> = ["-q", "-sS", "--connect-timeout", "5", "--max-time", &secs.to_string(), "-K", "-"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let r = exec(&curl(), &args, &cfg);
    let _ = std::fs::remove_file(&tmp);
    r
}
