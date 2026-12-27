//! Foldery z dyskami dystrybucji WSL.
use super::until0;
use windows::core::{w, HSTRING, PCWSTR, PWSTR};
use windows::Win32::System::Registry::*;

const LXSS: &str = r"Software\Microsoft\Windows\CurrentVersion\Lxss";

fn text(key: &str, val: PCWSTR) -> Option<String> {
    let mut b = vec![0u16; 32 << 10];
    let mut n = b.len() as u32 * 2;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            val,
            RRF_RT_REG_SZ,
            None,
            Some(b.as_mut_ptr() as _),
            Some(&mut n),
        )
    }
    .ok()
    .ok()?;
    Some(until0(&b)).filter(|s| s.len() > 3)
}
/// (folder, plik dysku) każdej dystrybucji zapisanej dla tego użytkownika.
pub fn wsl_disks() -> Vec<(String, String)> {
    let (mut h, mut v) = (HKEY::default(), vec![]);
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(LXSS), None, KEY_READ, &mut h) }.is_err() {
        return v;
    }
    for i in 0.. {
        let (mut b, mut n) = ([0u16; 256], 256u32);
        if unsafe { RegEnumKeyExW(h, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None) }.is_err() {
            break;
        }
        let key = format!(r"{LXSS}\{}", until0(&b));
        if let Some(d) = text(&key, w!("BasePath")) {
            let d = d.strip_prefix(r"\\?\").unwrap_or(&d).trim_end_matches('\\').to_string();
            let f = text(&key, w!("VhdFileName")).unwrap_or("ext4.vhdx".into());
            v.push((d.clone(), format!(r"{d}\{f}")))
        }
    }
    let _ = unsafe { RegCloseKey(h) };
    v
}
