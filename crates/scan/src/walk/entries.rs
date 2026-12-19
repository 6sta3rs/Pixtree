//! Wpisy folderu z bufora systemowego.
use super::win::packed_size;
use crate::{flags, u32_at, u64_at, unix, utf8};
use px_core::{CLOUD, LINK};

pub(super) struct Entry {
    pub(super) name: (u32, u32),
    pub(super) size: u64,
    pub(super) alloc: u64,
    pub(super) rec: usize,
    pub(super) mtime: u32,
    pub(super) flags: u16,
    pub(super) path: Option<Box<[u16]>>,
}

/// Wpisy z bufora FILE_ID_FULL_DIR_INFORMATION.
pub(super) fn parse(buf: &[u8], parent: &[u16], cluster: u64, names: &mut String, out: &mut Vec<Entry>) -> Option<()> {
    let mut o = 0;
    loop {
        let b = buf.get(o..)?;
        let name = b.get(80..80 + u32_at(b, 60)? as usize)?;
        if name != b".\0" && name != b".\0.\0" {
            let attr = u32_at(b, 56)?;
            let dir = attr & 0x10 != 0;
            let f = flags(dir, attr, u32_at(b, 64)?); // EaSize = tag, gdy to reparse point
            let start = names.len() as u32;
            utf8(name, names);
            let (mut size, mut alloc) = (u64_at(b, 40)?, u64_at(b, 48)?);
            if dir {
                (size, alloc) = (0, 0)
            }
            if cluster > 0 && f & (LINK | CLOUD) == 0 {
                // plik spakowany przez system (WOF) ma w spisie 0 bajtów, choć zajmuje miejsce: takich jest mało, dopytujemy
                if alloc == 0 && size > 0 {
                    alloc = packed_size(parent, name)
                }
                // niepełny klaster: mały plik trzymany w samej tabeli MFT, nie zajmuje nic
                if alloc % cluster != 0 {
                    alloc = 0
                }
            }
            let path = (dir && f & (LINK | CLOUD) == 0).then(|| {
                let mut p = Vec::with_capacity(parent.len() + 1 + name.len() / 2);
                p.extend_from_slice(parent);
                if p.last() != Some(&92) {
                    p.push(92)
                }
                p.extend(name.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])));
                p.into_boxed_slice()
            });
            let rec = (u64_at(b, 72)? & 0xFFFF_FFFF_FFFF) as usize;
            out.push(Entry {
                name: (start, names.len() as u32),
                size,
                alloc,
                rec,
                mtime: unix(u64_at(b, 24)?),
                flags: f,
                path,
            });
        }
        match u32_at(b, 0)? {
            0 => return Some(()),
            n => o += n as usize,
        }
    }
}
