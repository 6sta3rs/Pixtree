//! Co operacja zajmuje w trakcie: rozmiar, dyski i miejsce.
use super::list::measure;
use crate::{
    path::vp,
    plan::{standing, vol_of},
    sys, Job, Kind, Op,
};
use std::collections::HashMap;

/// Koszt pliku w bajtach: jego otwarcie, zapis i sprawdzenie trwa mniej więcej tyle, co skopiowanie tylu bajtów.
const FILE: u64 = 1 << 20;
#[derive(Default)]
pub(super) struct Load {
    /// (bajty, pliki)
    pub size: (u64, u64),
    /// (kolejność: 0 darmowe, 1 usuwanie, 2 ratunek przed usunięciem, 3 reszta; koszt)
    pub rank: (u8, u64),
    /// najwolniejszy z używanych dysków albo oba, gdy są podobne
    pub disks: Vec<String>,
    /// średnio od 512 KB na plik: sama nasyca dysk. Przy progu 4 MB plan mieszany na USB trwał 7–19% dłużej niż po kolei.
    /// Zmierzone ponownie z plikami kopiowanymi równolegle: 8,7 s, a bez tej zasady 9,8 s
    pub heavy: bool,
    pub bin: bool,
    /// dysk, na którym przybędzie `size.0`
    pub fills: Option<sys::Vol>,
}
/// Rozmiar i dysk operacji. `kinds` pamięta, które dyski są wolne.
pub(super) fn weigh(o: &Op, class: u8, forever: bool, kinds: &mut HashMap<String, (bool, String)>) -> Load {
    let (a, b) = (vol_of(&o.src), o.target().and_then(vol_of));
    let near = matches!((&a, &b), (Some(a), Some(b)) if a.id == b.id);
    if o.kind == Kind::NewDir || o.kind.moves() && near {
        return Load::default();
    }
    let size = measure(&o.src);
    // operacja zajmuje swój najwolniejszy dysk: C: -> USB nie przeszkadza C: -> drugi SSD
    let (mut slow, mut all) = (vec![], vec![]);
    for v in [&a, &b].into_iter().flatten() {
        let (drags, id) = kinds.entry(v.id.clone()).or_insert_with(|| {
            let (usb, spins) = sys::disk_kind(&v.root);
            (usb || spins, sys::disk_id(v))
        });
        if *drags {
            slow.push(id.clone())
        }
        all.push(id.clone())
    }
    let del = o.kind == Kind::Delete;
    Load {
        size,
        rank: (class + 1, if del { size.1 } else { size.0 + size.1 * FILE }),
        disks: if slow.is_empty() { all } else { slow },
        heavy: !del && size.0 / size.1.max(1) >= FILE / 2,
        bin: del && !forever,
        fills: b,
    }
}
impl Load {
    pub fn job(&self, o: &Op) -> Job {
        let disk = self.disks.first().cloned().unwrap_or_default();
        Job { bytes: self.size.0, files: self.size.1, disk, delete: o.kind == Kind::Delete }
    }
}
/// Wolne miejsce tam, gdzie trafi `dst`.
pub(super) fn space(dst: &str) -> Option<u64> {
    #[cfg(test)]
    if let Some(f) = &*ROOM.lock().unwrap() {
        return Some(f());
    }
    sys::free_space(&vp(&standing(dst)))
}
#[cfg(test)]
pub type Room = Box<dyn Fn() -> u64 + Send>;
/// Udawane wolne miejsce na dysku docelowym.
#[cfg(test)]
pub static ROOM: std::sync::Mutex<Option<Room>> = std::sync::Mutex::new(None);
