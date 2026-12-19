//! Kto trzyma plik (Restart Manager).
use super::{pw, until0, wide};
use std::path::PathBuf;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::System::RestartManager::*;

/// Programy trzymające pliki (Restart Manager nie zna folderów, podaj pliki).
pub fn who_locks(files: &[PathBuf]) -> Vec<String> {
    let names: Vec<Vec<u16>> = files
        .iter()
        .take(2000)
        .map(|f| {
            let v = wide(f);
            if v.len() < 260 {
                v[4..].to_vec()
            } else {
                v
            }
        })
        .collect();
    let ptrs: Vec<PCWSTR> = names.iter().map(|n| pw(n)).collect();
    if ptrs.is_empty() {
        return vec![];
    }
    let (mut s, mut key) = (0, [0u16; 64]);
    let mut out = vec![];
    unsafe {
        if RmStartSession(&mut s, None, PWSTR(key.as_mut_ptr())).0 != 0 {
            return out;
        }
        if RmRegisterResources(s, Some(&ptrs), None, None).0 == 0 {
            let mut info = vec![RM_PROCESS_INFO::default(); 32];
            let (mut need, mut n, mut why) = (0, 32, 0);
            if RmGetList(s, &mut need, &mut n, Some(info.as_mut_ptr()), &mut why).0 == 0 {
                for i in &info[..n as usize] {
                    let t = until0(&i.strAppName);
                    if !t.is_empty() && !out.contains(&t) {
                        out.push(t)
                    }
                }
            }
        }
        let _ = RmEndSession(s);
    }
    out
}
