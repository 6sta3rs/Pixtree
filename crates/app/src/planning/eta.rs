//! Ile zostało do końca planu: w trakcie z pomiaru, przed startem z poprzedniego wykonania.
use crate::state::*;
use px_plan::{Exec, Job, Kind, Lane, Op, Status};
use std::collections::HashMap;

/// Przedział, w którym prawda leżała przez około 3/4 czasu nagrań: od `x / WIDE` do `x * WIDE`.
const WIDE: f64 = 1.5;
// Praca w sekundach według założeń. Liczą się proporcje między bajtami a plikami, resztę poprawia pomiar.
fn copying(bytes: u64, files: u64) -> f64 {
    bytes as f64 / 200e6 + files as f64 * 0.002
}
/// Mały plik kosztuje też przy sprawdzaniu: bez tego plan wyglądał na skończony na 8 s przed końcem.
fn checking(bytes: u64, files: f64) -> f64 {
    bytes as f64 / 300e6 + files * 0.004
}
fn deleting(files: u64) -> f64 {
    files as f64 * 0.0002
}
fn cost(bytes: u64, files: u64, delete: bool, hash: bool) -> f64 {
    if delete {
        deleting(files)
    } else {
        copying(bytes, files) + if hash { checking(bytes, files as f64) } else { 0.0 }
    }
}
/// Praca jednego dysku; usuwanie osobno, bo biegnie obok kopiowania.
type Id = (String, bool);
#[derive(Default)]
struct Queue {
    done: f64,
    all: f64,
    busy: bool,
}
#[derive(Default)]
struct Pace {
    last: f64,
    /// zmierzone sekundy i praca, którą w nich zrobiono
    real: f64,
    plan: f64,
}
#[derive(Default)]
pub struct Eta {
    pace: HashMap<Id, Pace>,
    t: f64,
    /// sekundy bez pauzy
    pub run: f64,
    /// pozostałe sekundy; None, dopóki to byłoby zgadywanie
    pub left: Option<f64>,
    /// zrobiona część pracy, 0..1
    pub part: f32,
}
impl Eta {
    pub fn tick(&mut self, t: f64, p: &Exec, hash: bool) {
        let q = queues(&p.jobs.lock().unwrap(), &p.status.lock().unwrap(), &p.now().lanes, hash);
        self.step(t, p.pause.load(std::sync::atomic::Ordering::Relaxed), &q)
    }
    fn step(&mut self, t: f64, paused: bool, q: &HashMap<Id, Queue>) {
        let dt = t - std::mem::replace(&mut self.t, t);
        for (k, x) in q {
            let p = self.pace.entry(k.clone()).or_default();
            if !paused && (x.busy || x.done > p.last) {
                p.real += dt
            }
            p.plan += (x.done - p.last).max(0.0);
            p.last = x.done
        }
        let sum = |f: fn(&Queue) -> f64| q.values().map(f).sum::<f64>();
        let part = sum(|x| x.done) / sum(|x| x.all).max(1e-9);
        self.part = part as f32;
        if paused {
            return;
        }
        self.run += dt;
        // kolejka, która jeszcze czeka, dostaje najgorsze zmierzone tempo
        let known = q.keys().filter_map(|k| self.pace[k].rate()).fold(0.0, f64::max);
        if known == 0.0 || self.run < 5.0 || part < 0.01 && self.run < 60.0 {
            return;
        }
        let raw = q.iter().map(|(k, x)| (x.all - x.done).max(0.0) * self.pace[k].rate().unwrap_or(known));
        let raw = raw.fold(0.0, f64::max);
        // odlicza samo, a do nowego wyniku dochodzi łagodnie; im bliżej końca, tym szybciej
        let now = self.left.map_or(raw, |s| (s - dt).max(0.0));
        self.left = Some(now + (raw - now) * (1.0 - (-dt / (raw / 10.0).clamp(2.0, 60.0)).exp()));
    }
}
impl Pace {
    fn rate(&self) -> Option<f64> {
        (self.plan > 0.0 && self.real > 0.0).then(|| self.real / self.plan)
    }
}
fn queues(jobs: &[Job], st: &[Status], lanes: &[Lane], hash: bool) -> HashMap<Id, Queue> {
    let mut out: HashMap<Id, Queue> = HashMap::new();
    for (i, (j, s)) in jobs.iter().zip(st).enumerate() {
        let all = cost(j.bytes, j.files, j.delete, hash);
        // nieudana nie zrobi już nic, więc nie ma jej ani w pracy, ani w tempie
        if all == 0.0 || matches!(s, Status::Failed(..) | Status::Skipped) {
            continue;
        }
        let q = out.entry((j.disk.clone(), j.delete)).or_default();
        q.all += all;
        q.done += match (s, lanes.iter().find(|l| l.op == i)) {
            (Status::Done, _) => all,
            (_, Some(l)) if j.delete => deleting(l.files).min(all),
            (_, Some(l)) => {
                let seen = j.files as f64 * l.checked as f64 / j.bytes.max(1) as f64;
                (copying(l.done, l.files) + checking(l.checked, seen)).min(all)
            }
            _ => 0.0,
        };
        q.busy |= *s == Status::Running;
    }
    out
}
/// „4–9 min”, „poniżej 2 min”, „1 h 30 min – 3 h 20 min”.
pub fn span(left: f64) -> String {
    let (lo, hi) = ((left / WIDE / 60.0).round() as u64, (left * WIDE / 60.0).ceil() as u64);
    if lo == 0 {
        return if hi <= 1 {
            tr!("poniżej minuty", "under a minute").into()
        } else {
            trf!("poniżej {hi} min", "under {hi} min")
        };
    }
    if hi < 60 {
        return format!("{lo}–{hi} min");
    }
    let h = |m: u64| {
        let m = (m + 5) / 10 * 10;
        if m < 60 {
            format!("{m} min")
        } else if m % 60 == 0 {
            format!("{} h", m / 60)
        } else {
            format!("{} h {} min", m / 60, m % 60)
        }
    };
    format!("{} – {}", h(lo), h(hi))
}
/// Godziny, między którymi plan się skończy.
pub fn ends(left: f64) -> (String, String) {
    let at = |s: f64| crate::widgets::clock(crate::widgets::now() + s as u64);
    (at(left / WIDE), at(left * WIDE))
}

/// Tempo zmierzone na tej samej drodze: (dysk, ile razy wolniej od założeń, kiedy zmierzone).
pub type Rate = (String, f64, u64);
/// Droga operacji między dyskami. None: nic się nie kopiuje, więc trwa chwilę.
/// ponytail: litera dysku zamiast woluminu; dysk podłączony jako folder da złe tempo tylko w szacunku.
fn way(o: &Op, hash: bool, permanent: bool) -> Option<String> {
    let letter = |p: &str| p.get(..1).unwrap_or("").to_uppercase();
    let (a, b) = (letter(&o.src), letter(&o.dst));
    match o.kind {
        Kind::Delete => Some(format!("{a}{}", if permanent { "-" } else { "~" })),
        Kind::Rename | Kind::NewDir => None,
        Kind::Move if a == b => None,
        _ => Some(format!("{a}>{b}{}", if hash { "#" } else { "" })),
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Before {
    /// same przeniesienia na jednym dysku
    AtOnce,
    /// sekundy i data najstarszego użytego pomiaru
    About(f64, u64),
    Unknown,
}
impl App {
    /// Po wykonaniu zapamiętuje tempo każdej drogi, którą coś naprawdę pojechało.
    pub(crate) fn learn(&mut self) {
        let Some(e) = &self.exec else { return };
        let (jobs, st) = (e.p.jobs.lock().unwrap(), e.p.status.lock().unwrap());
        for ((o, j), s) in e.plan.ops.iter().zip(&*jobs).zip(&*st) {
            let pace = e.eta.pace.get(&(j.disk.clone(), j.delete)).filter(|p| p.real >= 5.0);
            if let (Status::Done, Some(r), Some(w)) = (s, pace.and_then(Pace::rate), way(o, e.o.hash, e.o.permanent)) {
                self.s.rates.insert(w, (j.disk.clone(), r, crate::widgets::now()));
            }
        }
    }
    /// Szacunek przed startem; tylko gdy każda droga w planie była już mierzona.
    pub(crate) fn before(&self, stuck: &std::collections::HashSet<usize>) -> Before {
        let mut q: HashMap<(&str, bool), f64> = HashMap::new();
        let mut old = u64::MAX;
        for (i, o) in self.plan.ops.iter().enumerate().filter(|x| !stuck.contains(&x.0)) {
            let Some(w) = way(o, self.s.hash, self.s.permanent) else { continue };
            let (Some(r), Some(n)) = (self.s.rates.get(&w), self.ov.net.get(&i)) else { return Before::Unknown };
            let del = o.kind == Kind::Delete;
            *q.entry((&r.0, del)).or_default() += cost(n.0, n.1, del, self.s.hash) * r.1;
            old = old.min(r.2)
        }
        if q.is_empty() {
            Before::AtOnce
        } else {
            Before::About(q.into_values().fold(0.0, f64::max), old)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Prawdziwe nagranie: 9 operacji, 2952 pliki, 36 s z dysku SSD na dysk USB.
    /// Wiersz: `t` sekundy, stany operacji, potem `operacja:bajty:pliki:sprawdzone` każdego toru.
    #[test]
    fn time_left_is_close_on_a_recorded_run() {
        for thin in [1, 4] {
            let (mut jobs, mut rows, mut end) = (vec![], vec![], 0.0);
            for l in include_str!("usb.trace").lines() {
                let w: Vec<&str> = l.split_whitespace().collect();
                let n = |i: usize| w[i].parse::<u64>().unwrap();
                let secs = || w[1].parse::<f64>().unwrap();
                match w[0] {
                    "op" => jobs.push(Job { bytes: n(2), files: n(3), disk: "U".into(), delete: w[1] == "del" }),
                    "t" => rows.push((secs(), w[2..].to_vec())),
                    _ => end = secs(),
                }
            }
            let (mut e, mut seen) = (Eta::default(), vec![]);
            for (t, w) in rows.into_iter().step_by(thin) {
                let st = w[0].chars().map(|c| match c {
                    'd' => Status::Done,
                    'r' => Status::Running,
                    _ => Status::Waiting,
                });
                let lanes = w[1..].iter().map(|l| {
                    let n: Vec<u64> = l.split(':').map(|x| x.parse().unwrap()).collect();
                    Lane { op: n[0] as usize, done: n[1], files: n[2], checked: n[3], ..Default::default() }
                });
                e.step(t, false, &queues(&jobs, &st.collect::<Vec<_>>(), &lanes.collect::<Vec<_>>(), true));
                seen.push((t, e.left))
            }
            assert!(seen.iter().all(|x| x.0 >= 5.0 || x.1.is_none()), "na początku milczy");
            for part in [0.25, 0.5, 0.75] {
                let (t, left) = seen.iter().find(|x| x.0 >= end * part).unwrap();
                let err = (left.unwrap() - (end - t)).abs() / (end - t);
                assert!(err < 0.3, "co {thin}. wiersz, {part}: {left:?} zamiast {}", end - t)
            }
            // próbki co 0,5 s: liczba może się poprawić ponad samo odliczanie najwyżej o ćwierć
            let jump = |w: &[(f64, Option<f64>)]| {
                w[0].1.zip(w[1].1).map_or(0.0, |(a, b)| (b - a + w[1].0 - w[0].0).abs() / a.max(5.0))
            };
            let top = seen.windows(2).map(jump).fold(0.0, f64::max);
            assert!(thin > 1 || top < 0.25, "największy skok {top}")
        }
    }
    #[test]
    fn failed_work_is_not_counted_as_speed() {
        let job = |d: &str| Job { bytes: 1 << 30, files: 1, disk: d.into(), delete: false };
        let jobs = [job("A"), job("A"), job("B")];
        let st = [Status::Failed(px_plan::Why::Locked, String::new()), Status::Running, Status::Waiting];
        let q = queues(&jobs, &st, &[Lane { op: 1, done: 1 << 29, ..Default::default() }], false);
        let (a, b) = (&q[&("A".to_string(), false)], &q[&("B".to_string(), false)]);
        assert!((a.done / a.all - 0.5).abs() < 0.01 && a.all == b.all && a.busy && !b.busy);
    }
    #[test]
    fn time_is_a_range() {
        let _g = crate::model::tests::home();
        assert_eq!((span(30.0).as_str(), span(60.0).as_str()), ("poniżej minuty", "1–2 min"));
        assert_eq!((span(360.0).as_str(), span(7200.0).as_str()), ("4–9 min", "1 h 20 min – 3 h"));
    }
}
