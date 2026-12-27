//! Pilnuje, żeby skan dysku odłączonego albo folderu usuniętego w trakcie skończył się błędem, a nie niepełnym drzewem.
use crate::{sys, walk};
use px_core::tr;

pub(crate) struct Root<'a> {
    path: &'a str,
    /// Trzymany do końca: po odłączeniu dysku nie ożyje, nawet gdy ten sam dysk zaraz wróci.
    held: Option<sys::Handle>,
    pub(crate) serial: u32,
    /// numer rekordu folderu; None = nie do porównania
    pub(crate) rec: Option<u32>,
}
impl<'a> Root<'a> {
    /// `ntfs`: dysk z dziennikiem zmian. Gdzie indziej numery plików bywają zmienne i nie wolno ich porównywać.
    pub(crate) fn new(path: &'a str, ntfs: bool) -> Self {
        let long = if path.starts_with("\\\\") { path.into() } else { format!("\\\\?\\{path}") };
        Root {
            path,
            held: sys::open_dir(&long).filter(sys::mounted),
            serial: sys::serial(path),
            rec: sys::record(&long).filter(|_| ntfs),
        }
    }
    /// Czy to nadal ten sam, dostępny folder na tym samym dysku.
    pub(crate) fn check(&self) -> Result<(), String> {
        walk::reach(self.path)?;
        let now = Root::new(self.path, self.rec.is_some());
        if self.held.as_ref().is_none_or(sys::mounted) && now.serial == self.serial && now.rec == self.rec {
            return Ok(());
        }
        Err(tr!(
            "Dysk albo folder został odłączony lub podmieniony w trakcie skanu",
            "The drive or folder was disconnected or replaced during the scan"
        )
        .into())
    }
}
