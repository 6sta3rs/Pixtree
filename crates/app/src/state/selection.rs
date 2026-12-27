//! Zaznaczenie: co jest celem polecenia, co jest chronione, jak do czegoś dojść w drzewie.
use crate::{model::*, state::*};
use px_core::{Id, ROOT};
use std::collections::HashSet;
use std::rc::Rc;

/// Skrót zbioru niezależny od kolejności.
fn digest<T: std::hash::Hash>(s: &HashSet<T>) -> u64 {
    use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
    let b = BuildHasherDefault::<DefaultHasher>::default();
    s.iter().fold(s.len() as u64, |a, x| a.wrapping_add(b.hash_one(x)))
}
impl App {
    /// Zaznaczone wiersze aktywnego panelu bez tych, które leżą w innym zaznaczonym.
    pub fn targets(&self) -> Rc<Vec<Key>> {
        self.count_targets();
        self.cache.borrow().list.clone()
    }
    /// (rozmiar, pliki) zaznaczonych.
    pub fn target_sum(&self) -> (u64, u64) {
        self.count_targets();
        self.cache.borrow().sum
    }
    pub(crate) fn count_targets(&self) {
        let v = self.views.get(&self.focus);
        let dups = self.page == Page::Dups;
        // skrót całej zawartości, nie tylko liczba: od tej listy zależy, co zostanie usunięte
        let key = Some((
            dups,
            self.focus,
            self.rev,
            v.and_then(|v| v.active),
            if dups { digest(&self.dupsel) } else { v.map_or(0, |v| digest(&v.sel)) },
        ));
        if self.cache.borrow().key == key {
            return;
        }
        let l = self.find_targets();
        let cx = self.cx();
        let sum = l.iter().fold((0, 0), |x, &k| {
            let y = cx.size(k, false);
            (x.0 + y.0, x.1 + y.1)
        });
        let mut c = self.cache.borrow_mut();
        (c.key, c.list, c.sum) = (key, Rc::new(l), sum);
    }
    /// Coś jest naprawdę zaznaczone, a nie tylko wskazane jako bieżące miejsce.
    pub fn chosen(&self) -> bool {
        self.page == Page::Dups || self.views.get(&self.focus).is_some_and(|v| !v.sel.is_empty())
    }
    pub(crate) fn find_targets(&self) -> Vec<Key> {
        if self.page == Page::Dups {
            let Some((d, _)) = self.dups else { return vec![] };
            return self.dupsel.iter().map(|&i| (d, RKey::Real(i))).collect();
        }
        let Some(v) = self.views.get(&self.focus) else { return vec![] };
        let mut s: Vec<Key> = v.sel.iter().copied().collect();
        if s.is_empty() {
            s.extend(v.active)
        }
        let cx = self.cx();
        s.retain(|&k| {
            let mut p = cx.parent(k);
            while let Some(x) = p {
                if v.sel.contains(&x) {
                    return false;
                }
                p = cx.parent(x)
            }
            true
        });
        s.sort_by_key(|&k| std::cmp::Reverse(cx.size(k, false).0));
        s
    }
    pub fn reals(&self) -> Vec<(u8, Id)> {
        let cx = self.cx();
        self.targets().iter().filter(|k| k.1 != RKey::Real(ROOT)).filter_map(|&k| cx.real(k)).collect()
    }
    pub fn active_real(&self) -> Option<(u8, Id)> {
        let k = self.views.get(&self.focus)?.active?;
        self.cx().real(k)
    }
    pub(crate) fn first_path(&self) -> Option<String> {
        let (d, i) = self.targets().first().and_then(|&k| self.cx().real(k))?;
        Some(self.cx().tree(d).path(i))
    }
    pub fn open_to(&mut self, v: u8, k: Key) {
        let mut up = vec![];
        {
            let cx = self.cx();
            let mut p = cx.parent(k);
            let mut c = k;
            while let Some(x) = p {
                up.push((x, c));
                c = x;
                p = cx.parent(x)
            }
        }
        let folded: Vec<Key> = {
            let cx = self.cx();
            up.iter()
                .filter(|(p, c)| {
                    let t = cx.size(*p, false).0;
                    cx.size(*c, false).0 < t / 200
                })
                .map(|x| x.0)
                .collect()
        };
        let w = self.view(v);
        w.open.extend(up.iter().map(|x| x.0));
        w.full.extend(folded);
        w.reveal = true;
        self.rev += 1;
    }
    pub fn select(&mut self, v: u8, k: Key) {
        let w = self.view(v);
        w.sel.clear();
        w.sel.insert(k);
        (w.active, w.anchor) = (Some(k), Some(k));
        self.focus = v
    }
    pub(crate) fn warn_protected(&mut self, paths: &[String]) -> bool {
        // ponytail: przy tysiącach ścieżek tylko pierwsze; usuwanie i plan i tak sprawdzają każdą w tle
        for p in paths.iter().take(200) {
            if let Some(r) = px_plan::protected(p, &self.s.protect) {
                self.note(&trf!("Chronione: {}", "Protected: {}", short(p)), &r, true);
                return true;
            }
        }
        false
    }
    /// Po każdej zmianie listy chronionych: zapamiętane powody i trafienia szukania są już nieaktualne.
    pub(crate) fn protect_changed(&mut self) {
        px_plan::set_protected(self.s.protect.clone());
        self.cache.borrow_mut().prot.clear();
        self.search_again()
    }
    pub fn prot(&self, k: Key) -> Option<String> {
        let (d, i) = self.cx().real(k)?;
        if i == ROOT {
            return Some(tr!("cały dysk", "whole drive").into());
        }
        // sprawdzanie zagląda na dysk, więc tylko raz na element
        if let Some(r) = self.cache.borrow().prot.get(&(d, i)) {
            return r.clone();
        }
        let r = px_plan::protected(&self.cx().tree(d).path(i), &self.s.protect);
        self.cache.borrow_mut().prot.insert((d, i), r.clone());
        r
    }
}
