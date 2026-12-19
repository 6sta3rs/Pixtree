//! Uprawnienia administratora.
use super::wide;
use px_core::{tr, trf};
use windows_sys::Win32::{
    Foundation::*,
    UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
};

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

/// Cytowanie argumentu zgodne z CommandLineToArgvW.
pub(super) fn quote(a: &str) -> String {
    if !a.is_empty() && !a.contains([' ', '\t', '\n', '\x0b', '"']) {
        return a.into();
    }
    let (mut o, mut bs) = (String::from("\""), 0);
    for c in a.chars() {
        if c == '"' {
            o.push_str(&"\\".repeat(bs + 1))
        }
        bs = if c == '\\' { bs + 1 } else { 0 };
        o.push(c);
    }
    o + &"\\".repeat(bs) + "\""
}
/// Uruchamia program ponownie z prośbą Windows o zgodę (UAC). Err, gdy użytkownik odmówi.
pub fn relaunch_as_admin(args: &[String]) -> Result<(), String> {
    let exe =
        std::env::current_exe().map_err(|_| tr!("Nie wiem, gdzie leży program", "Cannot tell where the program is"))?;
    let (verb, exe) = (wide("runas"), wide(&exe.to_string_lossy()));
    let args = wide(&args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" "));
    let mut i: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    i.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    i.fMask = SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
    (i.lpVerb, i.lpFile, i.lpParameters, i.nShow) = (verb.as_ptr(), exe.as_ptr(), args.as_ptr(), SW_SHOWNORMAL);
    if unsafe { ShellExecuteExW(&mut i) } != 0 {
        return Ok(());
    }
    Err(match unsafe { GetLastError() } {
        ERROR_CANCELLED => tr!("Nie wyrażono zgody administratora", "Administrator permission was not granted").into(),
        e => trf!(
            "Nie udało się uruchomić jako administrator (błąd {e})",
            "Could not start as administrator (error {e})"
        ),
    })
}
