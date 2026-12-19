//! Wątek skanu: czyta foldery z kolejki i dopisuje je do drzewa.
use super::{
    entries::{parse, Entry},
    win::{open_dir, show, NtQueryDirectoryFile, RtlSetThreadPlaceholderCompatibilityMode},
    Shared, Task,
};
use crate::{name_hash, rank, sys, Progress};
use px_core::{Id, DENIED, DIR, ROOT};
use std::{
    ptr::null_mut,
    sync::{atomic::Ordering::Relaxed, Condvar, Mutex},
    time::Duration,
};
use windows_sys::Win32::Foundation::{
    STATUS_DELETE_PENDING, STATUS_NO_MORE_FILES, STATUS_NO_SUCH_FILE, STATUS_OBJECT_NAME_NOT_FOUND,
    STATUS_OBJECT_PATH_NOT_FOUND,
};

pub(super) fn worker(m: &Mutex<Shared>, cv: &Condvar, p: &Progress, cluster: u64) {
    sys::quiet();
    // chcemy widzieć prawdziwe znaczniki plików z chmury (PHCM_EXPOSE_PLACEHOLDERS)
    unsafe {
        RtlSetThreadPlaceholderCompatibilityMode(2);
    }
    let mut buf = vec![0u64; 8 << 10]; // 64 KB, wyrównane do 8; większy bufor był wolniejszy
    let (mut names, mut list) = (String::new(), Vec::new());
    let mut s = m.lock().unwrap();
    loop {
        let t = loop {
            if p.cancel.load(Relaxed) {
                return;
            }
            if let Some(t) = s.pop() {
                break t;
            }
            if s.busy == 0 {
                cv.notify_all();
                return;
            }
            s = cv.wait_timeout(s, Duration::from_millis(50)).unwrap().0;
        };
        s.busy += 1;
        drop(s);

        let h = open_dir(&t.path);
        let err = loop {
            let st = match &h {
                Err(e) => *e,
                Ok(h) => {
                    let mut io = [0usize; 2];
                    let st = unsafe {
                        NtQueryDirectoryFile(
                            h.0,
                            null_mut(),
                            null_mut(),
                            null_mut(),
                            &mut io,
                            buf.as_mut_ptr() as *mut _,
                            (buf.len() * 8) as u32,
                            38,
                            0,
                            null_mut(),
                            0,
                        )
                    };
                    if st == 0 && io[1] > 0 {
                        let bytes =
                            unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, io[1].min(buf.len() * 8)) };
                        names.clear();
                        parse(bytes, &t.path, cluster, &mut names, &mut list);
                        add(&mut m.lock().unwrap(), cv, p, &t, &names, &mut list, cluster > 0);
                        if p.cancel.load(Relaxed) {
                            return;
                        }
                        continue;
                    }
                    st
                }
            };
            break st;
        };
        drop(h);
        s = m.lock().unwrap();
        match err {
            0 | STATUS_NO_MORE_FILES | STATUS_NO_SUCH_FILE => {}
            e if t.id == ROOT => s.root_error = Some(e),
            // folder zniknął w trakcie skanu
            STATUS_OBJECT_NAME_NOT_FOUND | STATUS_OBJECT_PATH_NOT_FOUND | STATUS_DELETE_PENDING => {}
            _ => {
                s.b.node_mut(t.id).flags |= DENIED;
                // odświeżanie bez uprawnień: zostaje to, co widział skan z uprawnieniami
                s.known.remove(&t.id);
                for (n, (size, alloc, mtime, f)) in s.files.remove(&t.id).unwrap_or_default() {
                    s.b.push(t.id, &n, size, alloc, mtime, f);
                }
                s.denied.push(show(&t.path));
            }
        }
        s.busy -= 1;
    }
}

/// Dopisuje wpisy jednego folderu do drzewa i kolejki.
fn add(s: &mut Shared, cv: &Condvar, p: &Progress, t: &Task, names: &str, list: &mut Vec<Entry>, ntfs: bool) {
    let (mut files, mut bytes, mut dirs) = (0, 0, 0);
    for mut e in list.drain(..) {
        let name = &names[e.name.0 as usize..e.name.1 as usize];
        let dir = e.flags & DIR != 0;
        if e.path.is_some() {
            if let Some(m) = s.known.get_mut(&t.id) {
                if m.get(name).is_some_and(|x| x.1 as usize == e.rec) {
                    m.remove(name);
                    continue;
                }
            }
        }
        // twardy link policzony już gdzie indziej zostaje zerem
        if !dir {
            if let Some(&(0, 0, m, _)) = s.files.get(&t.id).and_then(|f| f.get(name)) {
                if m == e.mtime {
                    (e.size, e.alloc) = (0, 0)
                }
            }
        }
        let next = s.b.len() as Id;
        // rekordy MFT są numerowane po kolei, więc wystarczy tablica; limit chroni przed bzdurnym numerem
        if ntfs && !dir && e.rec < 1 << 28 {
            if e.rec >= s.seen.len() {
                s.seen.resize((e.rec + 1).next_power_of_two(), 0)
            }
            let first = s.seen[e.rec];
            if first == 0 {
                s.seen[e.rec] = next
            } else {
                let parent = s.b.node_mut(first).parent;
                // ranga folderu czeka w jego polu `alloc` (zerowana przed finish)
                if t.rank < s.b.node_mut(parent).alloc {
                    let x = s.b.node_mut(first);
                    (x.size, x.alloc) = (0, 0);
                    s.seen[e.rec] = next;
                } else {
                    (e.size, e.alloc) = (0, 0)
                }
            }
            if first == 0 {
                bytes += e.alloc
            }
        } else {
            bytes += e.alloc
        }
        files += !dir as u64;
        let r = if dir { rank(t.rank, name_hash(name)) } else { 0 };
        let id = s.b.push(t.id, name, e.size, if dir { r } else { e.alloc }, e.mtime, e.flags);
        if dir {
            let top = if t.id == ROOT {
                s.top.push((name.into(), 0, 0));
                s.top.len() as u32 - 1
            } else {
                t.top
            };
            if let Some(path) = e.path {
                if e.rec <= u32::MAX as usize {
                    s.dirs.push((e.rec as u32, id))
                }
                s.put(Task { id, top, rank: r, rec: e.rec as u32, path });
                dirs += 1
            }
        }
    }
    if let Some(x) = s.top.get_mut(t.top as usize) {
        x.1 += bytes;
        x.2 += files
    }
    p.files.fetch_add(files, Relaxed);
    p.bytes.fetch_add(bytes, Relaxed);
    if dirs > 1 {
        cv.notify_all()
    }
}
