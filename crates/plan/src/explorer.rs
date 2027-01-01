//! Wpisy pixtree w menu Windows, tylko dla tego użytkownika. O tym, czy są włączone, mówi sam rejestr.
use px_core::{tr, trf};
use windows::core::HSTRING;
use windows::Win32::{Foundation::ERROR_FILE_NOT_FOUND, System::Registry::*, UI::Shell::*};

const BASE: &str = r"Software\Classes";
const FILE: &str = r"*\shell\Pixtree.Compress";
const DIR: &str = r"Directory\shell\Pixtree.Compress";
const TYPE: &str = "Pixtree.Archive";
const EXT: &str = ".pxt";

fn get(key: &str, name: &str) -> Option<String> {
    read(HKEY_CURRENT_USER, key, name)
}
fn read(root: HKEY, key: &str, name: &str) -> Option<String> {
    let (mut b, mut n) = (vec![0u16; 4096], 8192);
    let (k, v) = (HSTRING::from(key), HSTRING::from(name));
    let r = unsafe { RegGetValueW(root, &k, &v, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)) };
    r.is_ok().then(|| crate::sys::until0(&b))
}
fn put(key: &str, name: &str, text: &str) -> windows::core::Result<()> {
    let t: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let (k, v) = (HSTRING::from(key), HSTRING::from(name));
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &k, &v, REG_SZ.0, Some(t.as_ptr() as _), t.len() as u32 * 2) }.ok()
}
/// Usuwa klucz, w którym nic nie ma.
fn prune(key: &str) {
    let (mut h, mut keys, mut vals) = (HKEY::default(), 0, 0);
    let k = HSTRING::from(key);
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, &k, None, KEY_READ, &mut h).is_err() {
            return;
        }
        let r =
            RegQueryInfoKeyW(h, None, None, None, Some(&mut keys), None, None, Some(&mut vals), None, None, None, None);
        let _ = RegCloseKey(h);
        if r.is_ok() && (keys, vals) == (0, 0) {
            let _ = RegDeleteKeyW(HKEY_CURRENT_USER, &k);
        }
    }
}
/// (klucz, nazwa wartości, tekst)
fn entries(exe: &str) -> Vec<(String, &'static str, String)> {
    let icon = format!("\"{exe}\",0");
    let mut v = vec![];
    for k in [FILE, DIR] {
        v.push((k.into(), "MUIVerb", tr!("Kompresuj w pixtree", "Compress with pixtree").into()));
        v.push((k.into(), "Icon", icon.clone()));
        v.push((format!(r"{k}\command"), "", format!("\"{exe}\" --compress \"%1\"")));
    }
    v.push((TYPE.into(), "", tr!("Archiwum pixtree", "pixtree archive").into()));
    v.push((format!(r"{TYPE}\DefaultIcon"), "", icon));
    v.push((format!(r"{TYPE}\shell\open"), "MUIVerb", tr!("Wypakuj w pixtree", "Extract with pixtree").into()));
    v.push((format!(r"{TYPE}\shell\open\command"), "", format!("\"{exe}\" --extract \"%1\"")));
    v
}
fn exe() -> Result<String, String> {
    std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).map_err(|e| e.to_string())
}
fn refresh() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
}
/// Program zapisany w menu albo None, gdy wpisów nie ma.
fn registered(base: &str) -> Option<String> {
    get(&format!(r"{base}\{FILE}\command"), "")?.split('"').nth(1).map(Into::into)
}
/// Czyje są pliki .pxt. Ten widok łączy wpisy użytkownika z wpisami całego komputera, a nasz wpis zasłoniłby te drugie.
fn owner() -> Option<String> {
    read(HKEY_CLASSES_ROOT, EXT, "")
}
fn add(base: &str, exe: &str, owner: Option<String>) -> Result<(), String> {
    let no = |e: windows::core::Error| {
        trf!("Nie zapisałem wpisu w menu Windows: {e}", "Could not write the Windows menu entry: {e}")
    };
    for (k, n, t) in entries(exe) {
        put(&format!(r"{base}\{k}"), n, &t).map_err(no)?
    }
    let ext = format!(r"{base}\{EXT}");
    match owner.filter(|t| !t.is_empty() && t != TYPE) {
        None => put(&ext, "", TYPE).map_err(no),
        // cudzego powiązania nie zabieramy
        Some(_) => Err(tr!(
            "Pliki .pxt otwiera już inny program. Kompresowanie działa, a archiwa wypakujesz w oknie pixtree.",
            "Another program already opens .pxt files. Compressing works; extract archives in the pixtree window."
        )
        .into()),
    }
}
fn remove(base: &str) -> Result<(), String> {
    let ext = format!(r"{base}\{EXT}");
    if get(&ext, "").is_some_and(|t| t == TYPE) {
        let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(&ext), &HSTRING::new()) };
        prune(&ext)
    }
    for k in [FILE, DIR, TYPE] {
        let r = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(format!(r"{base}\{k}"))) };
        if r.is_err() && r != ERROR_FILE_NOT_FOUND {
            let e = windows::core::Error::from(r.to_hresult());
            return Err(trf!("Nie usunąłem wpisu z menu Windows: {e}", "Could not remove the Windows menu entry: {e}"));
        }
    }
    for k in [r"*\shell", "*", r"Directory\shell", "Directory"] {
        prune(&format!(r"{base}\{k}"))
    }
    Ok(())
}
/// Poprawia wpisy po przeniesieniu programu albo zmianie języka. Drugi egzemplarz nie zabiera ich działającemu.
fn mend(base: &str, exe: &str) -> bool {
    let Some(old) = registered(base) else { return false };
    let mine = px_core::norm(&old) == px_core::norm(exe) || !std::path::Path::new(&old).exists();
    if !mine || entries(exe).iter().all(|(k, n, t)| get(&format!(r"{base}\{k}"), n).as_ref() == Some(t)) {
        return false;
    }
    let _ = add(base, exe, owner());
    true
}
/// Czy wpisy są w menu Windows.
pub fn in_explorer() -> bool {
    registered(BASE).is_some()
}
pub fn set_in_explorer(on: bool) -> Result<(), String> {
    let r = if on { add(BASE, &exe()?, owner()) } else { remove(BASE) };
    refresh();
    r
}
pub fn mend_explorer() {
    if exe().is_ok_and(|e| mend(BASE, &e)) {
        refresh()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tylko pod własnym kluczem, który test na końcu usuwa. Prawdziwe menu zostaje nietknięte.
    #[test]
    fn entries_come_and_go_under_a_test_key() {
        struct Clean(String);
        impl Drop for Clean {
            fn drop(&mut self) {
                let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(&self.0)) };
            }
        }
        let c = Clean(format!(r"Software\pixtree-test-{}", std::process::id()));
        let base = c.0.as_str();
        let at = |k: &str| format!(r"{base}\{k}");
        let (old, new) = (r"C:\brak\stary & (1)\pixtree.exe", exe().unwrap());
        assert!(registered(base).is_none() && !mend(base, &new), "wyłączone zostaje wyłączone");

        put(&at("Directory"), "cudze", "x").unwrap();
        add(base, old, None).unwrap();
        assert_eq!(registered(base).as_deref(), Some(old));
        assert_eq!(get(&at(&format!(r"{DIR}\command")), ""), Some(format!("\"{old}\" --compress \"%1\"")));
        assert_eq!(get(&at(r"Pixtree.Archive\shell\open\command"), ""), Some(format!("\"{old}\" --extract \"%1\"")));
        assert_eq!(get(&at(EXT), "").as_deref(), Some(TYPE));

        assert!(mend(base, &new) && registered(base).as_deref() == Some(new.as_str()), "program przeniesiony");
        assert!(!mend(base, &new), "nic do poprawy");
        assert!(!mend(base, r"C:\inny\pixtree.exe"), "działający program zostaje w menu");
        px_core::lang::in_english(|| assert!(mend(base, &new), "zmiana języka"));
        assert_eq!(get(&at(FILE), "MUIVerb").as_deref(), Some("Compress with pixtree"));

        remove(base).unwrap();
        remove(base).unwrap();
        assert_eq!(get(&at("Directory"), "cudze").as_deref(), Some("x"), "cudza wartość zostaje");
        for k in ["*", r"Directory\shell", TYPE, EXT] {
            let mut h = HKEY::default();
            let r = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(at(k)), None, KEY_READ, &mut h) };
            assert_eq!(r, ERROR_FILE_NOT_FOUND, "{k}");
        }
        // rozszerzenie zajęte przez inny program zostaje jego
        put(&at(EXT), "", "Inny.Program").unwrap();
        assert!(add(base, &new, get(&at(EXT), "")).is_err() && registered(base).is_some());
        remove(base).unwrap();
        assert_eq!(get(&at(EXT), "").as_deref(), Some("Inny.Program"));
        // także wtedy, gdy zajął je dla całego komputera i u użytkownika nic nie widać
        assert!(read(HKEY_CLASSES_ROOT, ".txt", "").is_some());
        remove(base).unwrap();
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(at(EXT))) }.ok().unwrap();
        assert!(add(base, &new, Some("Inny.Program".into())).is_err() && get(&at(EXT), "").is_none());
    }
}
