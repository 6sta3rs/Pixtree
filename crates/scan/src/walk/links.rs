//! Pliki z kilkoma nazwami (twarde linki): rozmiar zostaje przy jednej.
use px_core::{Builder, Id};

/// Rozmiar dostaje nazwa w folderze o najniższej randze (czeka ona w `alloc` folderu, zerowana przed `finish`).
/// Liczone na końcu i na wszystkich nazwach, więc odświeżenie daje to samo co pełny skan.
/// `gone`: foldery, których już nie ma, razem z zawartością.
pub(super) fn settle(b: &mut Builder, gone: &[Id]) {
    let mut dead = vec![false; b.len()];
    for &i in gone {
        dead[i as usize] = true
    }
    let mut best: Vec<Id> = vec![]; // rekord -> najlepsza dotąd nazwa, 0 = jeszcze żadnej
    for i in 1..b.len() as Id {
        let x = *b.node_mut(i);
        // rodzic jest zawsze przed dzieckiem
        dead[i as usize] |= dead[x.parent as usize];
        if dead[i as usize] {
            b.node_mut(i).rec = 0; // następne odświeżenie nie ma szukać jego innych nazw
            continue;
        }
        let r = x.rec as usize;
        if r == 0 {
            continue;
        }
        if r >= best.len() {
            best.resize((r + 1).next_power_of_two(), 0)
        }
        let j = best[r];
        if j == 0 {
            best[r] = i;
            continue;
        }
        let other = b.node_mut(j).parent;
        let (win, lose) = if b.node_mut(x.parent).alloc < b.node_mut(other).alloc { (i, j) } else { (j, i) };
        best[r] = win;
        let l = b.node_mut(lose);
        let size = (std::mem::take(&mut l.size), std::mem::take(&mut l.alloc));
        let w = b.node_mut(win);
        // nazwa z folderu bez dostępu, która dotąd nie trzymała rozmiaru: nie ma skąd wziąć własnego
        if (w.size, w.alloc) == (0, 0) {
            (w.size, w.alloc) = size
        }
    }
}

#[cfg(test)]
mod t {
    use super::*;
    use px_core::{DIR, ROOT};
    #[test]
    fn one_name_keeps_the_size() {
        let mut b = Builder::new(8);
        let dirs = [30, 10, 20].map(|rank| b.push(ROOT, "d", 0, rank, 0, DIR));
        // folder o najniższej randze bez dostępu: jego nazwa ma zero ze starego skanu
        let names = [(0, 5), (1, 0), (2, 5)].map(|(d, size)| {
            let i = b.push(dirs[d], "f", size, size, 0, 0);
            b.node_mut(i).rec = 40;
            i
        });
        settle(&mut b, &[]);
        assert_eq!(names.map(|i| b.node_mut(i).size), [0, 5, 0]);
        b.node_mut(names[2]).size = 5;
        settle(&mut b, &[dirs[1]]); // zniknął: rozmiar bierze następny
        assert_eq!((b.node_mut(names[0]).size, b.node_mut(names[2]).size), (0, 5));
    }
}
