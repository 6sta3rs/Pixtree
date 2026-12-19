//! Pojemność i zajętość Kosza.
use super::volume::{fixed, Vol};
use std::fs;
use std::io;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::{
    Storage::FileSystem::GetDiskFreeSpaceExW,
    System::Registry::*,
    UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO},
};

fn reg(root: HKEY, key: &str, val: PCWSTR) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    (unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(key),
            val,
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as _),
            Some(&mut n),
        )
    }
    .0 == 0)
        .then_some(v)
}
/// Ile bajtów zmieści Kosz tego woluminu. None: Kosza nie ma albo jest wyłączony.
/// Ważne: za duży element powłoka usuwa NA ZAWSZE mimo wszystkich flag (sprawdzone w Windows 11), więc to jedyna prawdziwa zapora.
pub fn bin_capacity(v: &Vol) -> Option<u64> {
    if !fixed(&v.root) {
        return None;
    }
    const POL: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
    if [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].iter().any(|k| reg(*k, POL, w!("NoRecycleFiles")).unwrap_or(0) != 0) {
        return None;
    }
    const BB: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket";
    let guid = v.id.trim_start_matches(r"\\?\Volume").trim_end_matches('\\');
    let key = format!(r"{BB}\Volume\{guid}");
    if [BB, &key].iter().any(|k| reg(HKEY_CURRENT_USER, k, w!("NukeOnDelete")).unwrap_or(0) != 0) {
        return None;
    }
    let mut total = 0;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(&v.root), None, Some(&mut total), None) }.ok()?;
    // brak ustawień użytkownika: ostrożnie 4% dysku (system daje od 5%)
    let cap = reg(HKEY_CURRENT_USER, &key, w!("MaxCapacity")).map_or(total / 25, |mb| (mb as u64) << 20);
    let pol = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .iter()
        .filter_map(|k| reg(*k, POL, w!("RecycleBinSize")))
        .min()
        .unwrap_or(100);
    Some(cap.min(total / 100 * pol as u64))
}

/// Ile bajtów leży już w Koszu tego woluminu. None: nie da się odczytać.
pub fn bin_used(v: &Vol) -> Option<u64> {
    let mut i = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    match unsafe { SHQueryRecycleBinW(&HSTRING::from(&v.root), &mut i) } {
        Ok(()) => u64::try_from(i.i64Size).ok(),
        // na tym dysku nikt jeszcze nic nie usuwał
        _ => fs::symlink_metadata(format!("{}$Recycle.Bin", v.root))
            .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
            .then_some(0),
    }
}
