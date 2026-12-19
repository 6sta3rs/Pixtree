//! Lista dysków z modelem i magistralą.
use super::{ioctl, open, quiet, text, wide};
use crate::{u32_at, Drive};
use px_core::tr;
use std::{
    ptr::null_mut,
    sync::mpsc,
    time::{Duration, Instant},
};
use windows_sys::Win32::Storage::FileSystem::*;

/// Dane jednego woluminu ("C:\\"); None, gdy nie ma nośnika.
pub fn probe(root: &str) -> Option<Drive> {
    quiet();
    let w = wide(root);
    let kind = unsafe { GetDriveTypeW(w.as_ptr()) };
    const REMOVABLE: u32 = 2;
    const FIXED: u32 = 3;
    const REMOTE: u32 = 4;
    const RAM: u32 = 6;
    if ![REMOVABLE, FIXED, REMOTE, RAM].contains(&kind) {
        return None;
    }
    let (mut label, mut fs) = ([0u16; 261], [0u16; 261]);
    let (mut total, mut free) = (0, 0);
    let (mut spc, mut bps, mut a, mut b, mut serial) = (0, 0, 0, 0, 0);
    unsafe {
        if GetVolumeInformationW(
            w.as_ptr(),
            label.as_mut_ptr(),
            261,
            &mut serial,
            null_mut(),
            null_mut(),
            fs.as_mut_ptr(),
            261,
        ) == 0
        {
            return None;
        }
        GetDiskFreeSpaceExW(w.as_ptr(), null_mut(), &mut total, &mut free);
        GetDiskFreeSpaceW(w.as_ptr(), &mut spc, &mut bps, &mut a, &mut b);
    }
    let mut d = Drive {
        root: root.into(),
        label: text(&label),
        fs: text(&fs),
        total,
        free,
        serial,
        cluster: spc * bps,
        removable: kind == REMOVABLE,
        network: kind == REMOTE,
        ..Default::default()
    };
    if d.network {
        return Some(d);
    }
    if let Some(h) = open(&format!("\\\\.\\{}", root.trim_end_matches('\\')), 0, 0) {
        const QUERY: u32 = 0x2D1400; // IOCTL_STORAGE_QUERY_PROPERTY
        let mut q = [0u8; 12]; // STORAGE_PROPERTY_QUERY: PropertyId, QueryType = 0
        let mut o = [0u8; 1024];
        if let Some(n) = ioctl(&h, QUERY, &q, &mut o) {
            let s = |at| {
                u32_at(&o[..n], at).filter(|&p| p > 0).and_then(|p| o[..n].get(p as usize..)).map_or(
                    String::new(),
                    |b| {
                        String::from_utf8_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())])
                            .trim()
                            .to_string()
                    },
                )
            };
            d.model = format!("{} {}", s(12), s(16)).trim().into();
            let bus = u32_at(&o[..n], 28).unwrap_or(0);
            d.bus = match bus {
                1 => "SCSI",
                3 => "ATA",
                7 => "USB",
                8 => "RAID",
                9 => "iSCSI",
                10 => "SAS",
                11 => "SATA",
                12 => "SD",
                13 => "MMC",
                14 | 15 => tr!("Wirtualny", "Virtual"),
                16 => "Storage Spaces",
                17 => "NVMe",
                19 => "UFS",
                _ => "",
            }
            .into();
            d.removable |= matches!(bus, 7 | 12 | 13);
            if d.bus == "NVMe" {
                d.model = d.model.trim_start_matches("NVMe ").into()
            }
        }
        q[0] = 7; // StorageDeviceSeekPenaltyProperty
        if ioctl(&h, QUERY, &q, &mut o).is_some_and(|n| n >= 9) {
            d.spinning = Some(o[8] != 0)
        }
    }
    Some(d)
}

/// Dyski z literą. Każdy sprawdzany osobno, martwy dysk sieciowy jest pomijany po 2 s (uśpiony lokalny ma 10 s na start).
pub fn drives() -> Vec<Drive> {
    let mask = unsafe { GetLogicalDrives() };
    let (tx, rx) = mpsc::channel();
    let t0 = Instant::now();
    let mut wait = vec![];
    for i in (0..26).filter(|i| mask >> i & 1 == 1) {
        let root = format!("{}:\\", (b'A' + i as u8) as char);
        let net = unsafe { GetDriveTypeW(wide(&root).as_ptr()) } == 4;
        wait.push((i, t0 + Duration::from_secs(if net { 2 } else { 10 })));
        let tx = tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send((i, probe(&root)));
        });
    }
    let mut v = vec![];
    while let Some(end) = wait.iter().map(|w| w.1).max() {
        match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok((i, d)) => {
                wait.retain(|w| w.0 != i);
                v.extend(d)
            }
            Err(_) => break,
        }
    }
    v.sort_by(|a, b| a.root.cmp(&b.root));
    v
}
