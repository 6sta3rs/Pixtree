//! Przybliżanie kółkiem: kolejne kroki prowadzą do folderu, na który wskazywał kursor przy pierwszym.
use super::MapState;
use eframe::egui::{Event, MouseWheelUnit, Pos2};
use px_core::{Id, Tree, ROOT};

/// Folder, w który celował kursor. Po każdym kroku układ jest nowy, więc nie wolno pytać, co leży pod kursorem teraz.
#[derive(Clone, Copy)]
pub(super) struct Aim {
    at: Pos2,
    dir: Id,
}
/// O tyle punktów mysz może drgnąć przy kręceniu kółkiem, nie zmieniając celu.
const STILL: f32 = 12.0;

/// Ruch kółka w ząbkach.
pub(super) fn notches(e: &Event) -> Option<f32> {
    match e {
        Event::MouseWheel { unit: MouseWheelUnit::Point, delta, .. } => Some(delta.y / 50.0),
        Event::MouseWheel { delta, .. } => Some(delta.y),
        _ => None,
    }
}
/// Dziecko `root` na drodze do `dir`; None, gdy `dir` nie leży głębiej.
fn toward(t: &Tree, root: Id, dir: Id) -> Option<Id> {
    let mut i = dir;
    while i != ROOT && i != root {
        let p = t.get(i).parent;
        if p == root {
            return Some(i);
        }
        i = p
    }
    None
}
impl MapState {
    /// Dokąd wejdzie następny krok, jeśli mysz się nie ruszyła od poprzedniego.
    pub(super) fn next(&self, t: &Tree, q: Pos2) -> Option<Id> {
        self.aim.filter(|a| a.at.distance(q) <= STILL).and_then(|a| toward(t, self.root, a.dir))
    }
    /// `under`: kafelek pod kursorem `q`, `n`: ząbki (dodatnie przybliżają). Najwyżej jeden poziom na raz.
    pub(super) fn wheel(&mut self, t: &Tree, under: Option<Id>, q: Pos2, n: f32) {
        if n == 0.0 {
            return;
        }
        if self.turn * n < 0.0 {
            self.turn = 0.0
        }
        self.turn += n;
        if self.turn.abs() < 0.99 {
            return;
        }
        self.turn = 0.0;
        // cel zostaje, dopóki mysz stoi i mapa pokazuje miejsce na drodze do niego
        let on_way = |a: &Aim| a.dir == self.root || toward(t, self.root, a.dir).is_some();
        if !self.aim.as_ref().is_some_and(|a| a.at.distance(q) <= STILL && on_way(a)) {
            self.aim = under.map(|i| Aim { at: q, dir: if t.get(i).is_dir() { i } else { t.get(i).parent } })
        }
        if n < 0.0 {
            if self.root != ROOT {
                self.root = t.get(self.root).parent
            }
        } else if let Some(i) = self.aim.and_then(|a| toward(t, self.root, a.dir)) {
            self.root = i
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;
    use px_core::{Builder, DIR};

    #[test]
    fn wheel_keeps_the_folder_it_was_aimed_at() {
        let mut b = Builder::new(8);
        let a = b.push(ROOT, "a", 0, 0, 0, DIR);
        let aa = b.push(a, "aa", 0, 0, 0, DIR);
        let f = b.push(aa, "f", 100, 100, 0, 0);
        let ab = b.push(a, "ab", 0, 0, 0, DIR);
        let g = b.push(ab, "g", 50, 50, 0, 0);
        let t = b.finish("C:\\");
        let id = |p: &str| t.find(p).unwrap();
        let _ = (f, g);
        let (a, aa, ab) = (id("C:\\a"), id("C:\\a\\aa"), id("C:\\a\\ab"));
        let (f, g) = (id("C:\\a\\aa\\f"), id("C:\\a\\ab\\g"));
        let (q, mut m) = (pos2(100.0, 100.0), MapState::default());
        m.wheel(&t, Some(f), q, 1.0);
        assert_eq!((m.root, m.next(&t, q)), (a, Some(aa)));
        // nowy układ podsunął pod kursor inny folder, a mysz tylko drgnęła
        m.wheel(&t, Some(g), pos2(103.0, 98.0), 1.0);
        assert_eq!(m.root, aa);
        // cel osiągnięty: dalsze kręcenie nigdzie nie wchodzi
        m.wheel(&t, Some(g), q, 1.0);
        assert_eq!(m.root, aa);
        // w tył i znów do przodu wraca tą samą drogą
        m.wheel(&t, Some(g), q, -1.0);
        m.wheel(&t, Some(g), q, 1.0);
        assert_eq!(m.root, aa);
        // ruch myszy wybiera nowy cel; ułamki z touchpada sumują się do jednego kroku
        m.root = a;
        let q = pos2(300.0, 100.0);
        m.wheel(&t, Some(g), q, 0.4);
        assert_eq!(m.root, a);
        m.wheel(&t, Some(g), q, 0.6);
        assert_eq!(m.root, ab);
        // mapa przestawiona inaczej niż kółkiem: stary cel już nie obowiązuje
        m.root = aa;
        m.wheel(&t, Some(f), q, 1.0);
        assert_eq!(m.root, aa);
        for _ in 0..5 {
            m.wheel(&t, None, q, -1.0)
        }
        assert_eq!(m.root, ROOT);
    }
}
