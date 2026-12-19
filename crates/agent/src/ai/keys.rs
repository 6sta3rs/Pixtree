//! Klucze API w Menedżerze poświadczeń Windows (wpis „pixtree:<dostawca>”), nigdy w pliku.
use std::ffi::c_void;

#[repr(C)]
struct Credential {
    flags: u32,
    kind: u32,
    target: *const u16,
    comment: *const u16,
    written: [u32; 2],
    blob_size: u32,
    blob: *const u8,
    persist: u32,
    attr_count: u32,
    attrs: *const c_void,
    alias: *const u16,
    user: *const u16,
}
const GENERIC: u32 = 1;
const LOCAL_MACHINE: u32 = 2;

#[link(name = "advapi32")]
extern "system" {
    fn CredWriteW(c: *const Credential, flags: u32) -> i32;
    fn CredReadW(target: *const u16, kind: u32, flags: u32, out: *mut *mut Credential) -> i32;
    fn CredDeleteW(target: *const u16, kind: u32, flags: u32) -> i32;
    fn CredFree(p: *const c_void);
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn target(provider: &str) -> Vec<u16> {
    wide(&format!("pixtree:{provider}"))
}
pub fn set_key(provider: &str, key: &str) -> Result<(), String> {
    if key.trim().is_empty() {
        return Err(px_core::tr!("Klucz jest pusty", "The key is empty").into());
    }
    let t = target(provider);
    let user = wide("pixtree");
    let c = Credential {
        flags: 0,
        kind: GENERIC,
        target: t.as_ptr(),
        comment: std::ptr::null(),
        written: [0; 2],
        blob_size: key.len() as u32,
        blob: key.as_ptr(),
        persist: LOCAL_MACHINE,
        attr_count: 0,
        attrs: std::ptr::null(),
        alias: std::ptr::null(),
        user: user.as_ptr(),
    };
    // SAFETY: wszystkie wskaźniki żyją do końca wywołania, Windows kopiuje dane.
    if unsafe { CredWriteW(&c, 0) } != 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error().to_string())
    }
}
pub fn key(provider: &str) -> Option<String> {
    let t = target(provider);
    let mut out: *mut Credential = std::ptr::null_mut();
    // SAFETY: Windows wypełnia `out`, zwalniamy go przez CredFree.
    unsafe {
        if CredReadW(t.as_ptr(), GENERIC, 0, &mut out) == 0 || out.is_null() {
            return None;
        }
        let c = &*out;
        let b = std::slice::from_raw_parts(c.blob, c.blob_size as usize).to_vec();
        CredFree(out as *const c_void);
        String::from_utf8(b).ok()
    }
}
pub fn delete_key(provider: &str) {
    // SAFETY: tylko nazwa wpisu.
    unsafe {
        CredDeleteW(target(provider).as_ptr(), GENERIC, 0);
    }
}
