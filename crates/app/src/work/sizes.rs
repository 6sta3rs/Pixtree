//! Rozmiar na dysku w tej chwili. Skan mógł się zestarzeć, a usunięcie na stałe pokazuje i potwierdza stan bieżący.
use crate::{state::*, work::*};
use px_core::{fmt_num, fmt_size};

impl App {
    /// (bajty, pliki) razem dla tych ścieżek; None, dopóki liczenie w tle się nie skończy.
    pub(crate) fn size_now(&mut self, paths: &[String]) -> Option<(u64, u64)> {
        let new: Vec<String> = paths.iter().filter(|p| !self.sizes.1.contains_key(*p)).cloned().collect();
        if !new.is_empty() {
            self.sizes.1.extend(new.iter().map(|p| (p.clone(), None)));
            let n = self.sizes.0;
            self.bg(move || Msg::Sizes(n, new.into_iter().map(|p| (px_plan::measure(&p), p)).collect()))
        }
        let one = |p: &String| self.sizes.1.get(p).copied().flatten();
        paths.iter().try_fold((0, 0), |x, p| one(p).map(|y| (x.0 + y.0, x.1 + y.1)))
    }
    /// Co plan skasuje na stałe.
    pub(crate) fn for_good(&self) -> Vec<String> {
        let del = self.plan.ops.iter().filter(|o| self.s.permanent && o.kind == px_plan::Kind::Delete);
        del.map(|o| o.src.clone()).collect()
    }
    /// Plan, który kasuje na stałe, rusza tylko ze strony, na której stoi lista tych rzeczy z rozmiarami.
    pub(crate) fn may_start(&mut self) -> bool {
        let v = self.for_good();
        if v.is_empty() {
            return true;
        }
        if self.page == Page::Review {
            return self.size_now(&v).is_some();
        }
        self.forget_sizes();
        self.page = Page::Review;
        self.note(
            tr!("Zobacz, co zniknie na stałe", "See what goes permanently"),
            tr!("Lista jest po prawej. Potem wykonaj plan.", "The list is on the right. Then run the plan."),
            false,
        );
        false
    }
    /// Następne `size_now` liczy od nowa, a spóźniony wynik poprzedniego liczenia przepada.
    pub(crate) fn forget_sizes(&mut self) {
        self.sizes = (self.sizes.0 + 1, Default::default())
    }
    pub(crate) fn got_sizes(&mut self, n: u64, v: Vec<((u64, u64), String)>) {
        if n == self.sizes.0 {
            self.sizes.1.extend(v.into_iter().map(|(s, p)| (p, Some(s))));
            // na przeczytanie rozmiaru jest tyle samo czasu, co na przeczytanie pytania
            if let Some(s) = &mut self.sure {
                s.1 = Instant::now()
            }
        }
    }
}
pub(crate) fn size_line(s: Option<(u64, u64)>) -> String {
    match s {
        Some((b, n)) => {
            format!("{} · {} {}", fmt_size(b), fmt_num(n), trn!(n, "plik", "pliki", "plików"; "file", "files"))
        }
        None => tr!("Liczę rozmiar na dysku…", "Measuring the size on disk…").into(),
    }
}
