//! Ścieżki od agenta i z czatu: tylko zwykłe, z literą dysku, i nigdy w miejscach chronionych.
use crate::clean;
use px_core::data_dir;

/// Ścieżka od agenta -> "C:\\folder\\plik". Tylko zwykłe ścieżki z literą dysku: adres sieciowy kazałby Windows
/// zalogować się do obcego serwera, a "..", "\\\\?\\" czy kropka na końcu omijałyby ochronę folderów systemowych.
pub fn drive_path(p: &str) -> Result<String, String> {
    let s = p.trim().replace('/', "\\");
    let show = clean(p, 200);
    let b = s.as_bytes();
    if b.len() < 2 || !b[0].is_ascii_alphabetic() || b[1] != b':' || (b.len() > 2 && b[2] != b'\\') {
        return Err(format!("'{show}': expected an absolute path with a drive letter, such as C:\\folder"));
    }
    let parts: Vec<&str> = s[2..].split('\\').filter(|c| !c.is_empty()).collect();
    for c in &parts {
        if c.ends_with(['.', ' '])
            || c.starts_with(' ')
            || c.contains(['<', '>', ':', '"', '|', '?', '*'])
            || clean(c, usize::MAX) != **c
        {
            return Err(format!("'{show}': '{}' is not a valid file or folder name", clean(c, 60)));
        }
    }
    Ok(format!("{}:\\{}", (b[0] as char).to_ascii_uppercase(), parts.join("\\")))
}
/// Powód odmowy zmiany `path` (usunięcie, przeniesienie, zapis w środku): system, cały dysk albo pliki pixtree.
pub fn refuse(path: &str) -> Option<String> {
    let exe = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.to_path_buf()));
    let own: Vec<String> =
        [Some(data_dir()), exe].into_iter().flatten().map(|p| p.to_string_lossy().into_owned()).collect();
    px_plan::protected(path, &own)
}
