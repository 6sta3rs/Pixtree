//! Uruchamianie programów AI (claude, codex, gemini) i zapytania HTTP przez systemowy curl.exe.
use px_core::trf;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const NO_WINDOW: u32 = 0x0800_0000;
/// najdłuższe czekanie na odpowiedź programu AI, w sekundach
const LIMIT: u64 = 600;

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
    exec_for(exe, args, input, LIMIT)
}
fn slurp(mut r: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut b = vec![];
        let _ = r.read_to_end(&mut b);
        String::from_utf8_lossy(&b).trim().to_string()
    })
}
/// Jak `exec`, ale program, który nie skończy w `secs` sekund, jest zabijany: inaczej czat czekałby bez końca.
pub fn exec_for(exe: &str, args: &[String], input: &str, secs: u64) -> Result<String, String> {
    let mut c = if exe.to_lowercase().ends_with(".cmd") {
        let mut c = Command::new("cmd.exe");
        c.arg("/C").arg(exe);
        c
    } else {
        Command::new(exe)
    };
    c.args(args).creation_flags(NO_WINDOW).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut ch = c.spawn().map_err(|e| trf!("Nie mogę uruchomić {exe}: {e}", "Cannot run {exe}: {e}"))?;
    // wejście i oba wyjścia w osobnych wątkach: pełny potok po żadnej stronie nie zatrzyma programu.
    // Program, który kończy się od razu (np. brak logowania), zamyka wejście: ważny jest jego błąd, nie nasz.
    let (mut stdin, data) = (ch.stdin.take().unwrap(), input.to_string());
    std::thread::spawn(move || stdin.write_all(data.as_bytes()));
    let (so, se) = (slurp(ch.stdout.take().unwrap()), slurp(ch.stderr.take().unwrap()));
    let end = Instant::now() + Duration::from_secs(secs);
    let status = loop {
        match ch.try_wait().map_err(|e| e.to_string())? {
            Some(s) => break s,
            None if Instant::now() > end => {
                // ponytail: zabija sam program; proces uruchomiony przez skrypt .cmd może jeszcze chwilę żyć
                let _ = ch.kill();
                return Err(trf!("Brak odpowiedzi przez {secs} s", "No answer for {secs} s"));
            }
            None => std::thread::sleep(Duration::from_millis(30)),
        }
    };
    let (so, se) = (so.join().unwrap_or_default(), se.join().unwrap_or_default());
    if status.success() {
        return Ok(so);
    }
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
        // znak nowej linii w kluczu dopisałby curlowi własne opcje
        cfg += &format!("header = \"{}\"\n", h.replace(['"', '\\', '\r', '\n'], ""));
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
