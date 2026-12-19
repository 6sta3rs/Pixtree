//! Powłoka Windows: otwieranie, Eksplorator, skróty.
use super::{io_err, until0};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use windows::core::{Interface, HSTRING, PCWSTR};
use windows::Win32::{
    System::Com::*,
    UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
};

/// Osobny wątek z COM: okno programu może mieć własny tryb COM.
pub fn com<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|s| {
        s.spawn(|| unsafe {
            let ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok();
            let r = f();
            if ok {
                CoUninitialize()
            }
            r
        })
        .join()
    })
    .unwrap_or_else(|e| std::panic::resume_unwind(e))
}

fn coinit() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    }
}
pub fn shell(verb: &str, path: &str) -> io::Result<()> {
    coinit();
    let (v, p) = (HSTRING::from(verb), HSTRING::from(path));
    let dir = HSTRING::from(Path::new(path).parent().unwrap_or(Path::new(path)).as_os_str());
    let mut i = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        lpVerb: PCWSTR(v.as_ptr()),
        lpFile: PCWSTR(p.as_ptr()),
        lpDirectory: PCWSTR(dir.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC | if verb == "properties" { SEE_MASK_INVOKEIDLIST } else { 0 },
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut i) }.map_err(io_err)
}
pub fn select(path: &str) -> io::Result<()> {
    coinit();
    let mut id = std::ptr::null_mut();
    unsafe {
        SHParseDisplayName(&HSTRING::from(path), None, &mut id, 0, None).map_err(io_err)?;
        let r = SHOpenFolderAndSelectItems(id, None, 0).map_err(io_err);
        CoTaskMemFree(Some(id as _));
        r
    }
}

/// (nazwa skrótu, dokąd prowadzi) z Pulpitu (bez podfolderów, bywają ogromne) i menu Start.
pub fn shortcuts() -> Vec<(String, String)> {
    com(|| unsafe {
        let mut dirs: Vec<(bool, PathBuf)> = [
            (false, FOLDERID_Desktop),
            (false, FOLDERID_PublicDesktop),
            (true, FOLDERID_StartMenu),
            (true, FOLDERID_CommonStartMenu),
        ]
        .iter()
        .filter_map(|(deep, f)| {
            let p = SHGetKnownFolderPath(f, KF_FLAG_DEFAULT, None).ok()?;
            let s = OsString::from_wide(p.as_wide());
            CoTaskMemFree(Some(p.0 as _));
            Some((*deep, s.into()))
        })
        .collect();
        let mut out = vec![];
        let Ok(l) = CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER) else { return out };
        let Ok(f) = l.cast::<IPersistFile>() else { return out };
        while let Some((deep, d)) = dirs.pop() {
            for e in fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    if deep {
                        dirs.push((true, p))
                    }
                    continue;
                }
                if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
                    continue;
                }
                let mut b = [0u16; 1024];
                if f.Load(&HSTRING::from(p.as_os_str()), STGM_READ).is_ok()
                    && l.GetPath(&mut b, std::ptr::null_mut(), 4).is_ok()
                    && b[0] != 0
                {
                    out.push((p.file_stem().unwrap_or_default().to_string_lossy().into(), until0(&b)));
                }
            }
        }
        out
    })
}
