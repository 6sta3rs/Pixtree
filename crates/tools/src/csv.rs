use px_core::{tr, trf, Id, Tree, CLOUD, DIR, LINK};
use std::{fmt::Write as _, fs, io::Write, path::Path};
use windows_sys::Win32::{
    Foundation::{FILETIME, SYSTEMTIME},
    System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
};

fn local(unix: u32) -> SYSTEMTIME {
    let v = (unix as u64 + 11_644_473_600) * 10_000_000;
    let ft = FILETIME { dwLowDateTime: v as u32, dwHighDateTime: (v >> 32) as u32 };
    // SAFETY: wskaźniki na lokalne struktury POD
    unsafe {
        let (mut u, mut l): (SYSTEMTIME, SYSTEMTIME) = std::mem::zeroed();
        FileTimeToSystemTime(&ft, &mut u);
        if SystemTimeToTzSpecificLocalTime(std::ptr::null(), &u, &mut l) == 0 {
            u
        } else {
            l
        }
    }
}

/// CSV w układzie WizTree (UTF-8 z BOM). Zwraca liczbę wierszy. Plik pojawia się dopiero, gdy jest cały.
pub fn export_csv(t: &Tree, from: Id, out: &Path) -> Result<u64, String> {
    let mut tmp = out.as_os_str().to_owned();
    tmp.push(".pixtree-part");
    let r = write(t, from, Path::new(&tmp)).and_then(|n| fs::rename(&tmp, out).map(|_| n));
    r.map_err(|e| {
        let _ = fs::remove_file(&tmp);
        trf!("Nie udało się zapisać pliku: {e}", "Could not save the file: {e}")
    })
}
fn write(t: &Tree, from: Id, out: &Path) -> std::io::Result<u64> {
    let mut folders = vec![0u32; t.nodes.len()];
    let mut dirs = vec![];
    t.walk(from, &mut |i, n| {
        if n.is_dir() {
            dirs.push(i)
        }
        n.flags & LINK == 0
    });
    for &i in dirs.iter().skip(1).rev() {
        folders[t.get(i).parent as usize] += folders[i as usize] + 1
    }

    let mut w = std::io::BufWriter::with_capacity(1 << 20, fs::File::create(out)?);
    let header = tr!(
        "\u{FEFF}Nazwa pliku,Rozmiar,Przydzielono,Zmodyfikowano,Atrybuty,Pliki,Foldery\r\n",
        "\u{FEFF}File Name,Size,Allocated,Modified,Attributes,Files,Folders\r\n"
    );
    w.write_all(header.as_bytes())?;
    let mut path = t.path(from).trim_end_matches('\\').to_string();
    let (mut line, mut rows, mut st, mut last) = (String::new(), 0, vec![(from, 0)], (0, local(0)));
    while let Some((i, plen)) = st.pop() {
        let n = t.get(i);
        if n.is_gone() {
            continue;
        }
        if i != from {
            path.truncate(plen);
            path.push('\\');
            path += t.name(i)
        }
        line.clear();
        line.push('"');
        if path.contains('"') {
            line += &path.replace('"', "\"\"")
        } else {
            line += &path
        }
        let _ = write!(line, "{}\",{},{},", if n.is_dir() { "\\" } else { "" }, n.size, n.alloc);
        if n.mtime != 0 {
            if last.0 != n.mtime {
                last = (n.mtime, local(n.mtime))
            }
            let d = &last.1;
            let _ = write!(
                line,
                "{}.{:02}.{:02} {:02}:{:02}:{:02}",
                d.wYear, d.wMonth, d.wDay, d.wHour, d.wMinute, d.wSecond
            );
        }
        // atrybuty tylko te, które zna drzewo: katalog, dowiązanie, offline
        let at = [(DIR, 16), (LINK, 1024), (CLOUD, 4096)]
            .iter()
            .map(|&(f, a)| if n.flags & f != 0 { a } else { 0 })
            .sum::<u32>();
        let _ = write!(line, ",{at},{},{}\r\n", if n.is_dir() { n.files } else { 0 }, folders[i as usize]);
        w.write_all(line.as_bytes())?;
        rows += 1;
        if n.flags & LINK == 0 {
            st.extend(t.kids(i).iter().rev().map(|&k| (k, path.len())))
        }
    }
    w.flush()?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use px_core::{Builder, ROOT};
    #[test]
    fn rows() {
        let mut b = Builder::new(8);
        let a = b.push(ROOT, "Ą, b", 0, 0, 0, DIR);
        let s = b.push(a, "S", 0, 0, 0, DIR);
        b.push(s, "x\"y.txt", 5, 8, 1_766_000_000, 0);
        b.push(a, "z", 9, 16, 0, 0);
        let gone = b.push(ROOT, "gone", 1, 1, 0, 0);
        let mut t = b.finish("C:\\");
        t.remove(gone);
        let d = crate::dup::tests::Tmp::new("csv");
        let f = d.0.join("o.csv");
        assert_eq!(export_csv(&t, ROOT, &f).unwrap(), 5);
        let s = fs::read_to_string(&f).unwrap();
        let l: Vec<_> = s.lines().collect();
        assert!(s.starts_with('\u{FEFF}'));
        assert_eq!(l[1], "\"C:\\\",14,24,,16,2,2");
        assert_eq!(l[2], "\"C:\\Ą, b\\\",14,24,,16,2,1");
        assert_eq!(l[3], "\"C:\\Ą, b\\z\",9,16,,0,0,0");
        assert!(
            l[5].starts_with("\"C:\\Ą, b\\S\\x\"\"y.txt\",5,8,2025.12.17 ") && l[5].ends_with(",0,0,0"),
            "{}",
            l[5]
        );
        assert_eq!(export_csv(&t, a, &f).unwrap(), 4); // nadpisanie
        assert_eq!(fs::read_dir(&d.0).unwrap().count(), 1);
        assert!(export_csv(&t, ROOT, &d.0.join("brak").join("o.csv")).is_err());
    }
}
