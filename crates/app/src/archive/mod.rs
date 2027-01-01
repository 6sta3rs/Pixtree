//! Pakowanie i rozpakowywanie od razu: jedna praca w tle, reszta w kolejce. Tę samą kartę pokazuje okno programu i małe okno z menu Windows.
mod card;
mod window;

pub(crate) use card::draw;
pub(crate) use window::from_explorer;

use crate::{widgets::*, work::crash};
use eframe::egui::Color32;
use px_core::{fmt_num, fmt_size};
use px_plan::Exec;
use std::collections::VecDeque;
use std::sync::{atomic::Ordering::Relaxed, Arc};
use std::thread::JoinHandle;

/// (ścieżka, czy rozpakować)
pub(crate) type Task = (String, bool);

pub(crate) struct Archive {
    pub p: Arc<Exec>,
    pub now: Task,
    run: Option<JoinHandle<Done>>,
    pub queue: VecDeque<Task>,
    done: Vec<Done>,
    /// nowe pliki i foldery, których drzewa jeszcze nie pokazują
    pub fresh: Vec<String>,
    /// oryginały, z których wyszło mniejsze archiwum
    pub smaller: Vec<String>,
}
/// Skończona praca, gotowa do pokazania.
struct Done {
    title: String,
    lines: Vec<(String, Color32)>,
    err: bool,
    path: Option<String>,
    smaller: bool,
}
impl Archive {
    pub fn new(mut v: VecDeque<Task>) -> Option<Self> {
        let now = v.pop_front()?;
        let mut a =
            Archive { p: Default::default(), now, run: None, queue: v, done: vec![], fresh: vec![], smaller: vec![] };
        a.start();
        Some(a)
    }
    fn start(&mut self) {
        self.p = Default::default();
        let ((path, extract), p) = (self.now.clone(), self.p.clone());
        self.run = Some(std::thread::spawn(move || if extract { unpacked(&path, &p) } else { packed(&path, &p) }))
    }
    pub fn runs(&self) -> bool {
        self.run.is_some()
    }
    /// Odbiera skończoną pracę i zaczyna następną z kolejki.
    pub fn poll(&mut self) {
        let Some(j) = self.run.take_if(|j| j.is_finished()) else { return };
        let d = j.join().unwrap_or_else(|_| failed(&self.now, crash()));
        self.fresh.extend(d.path.clone());
        if d.smaller {
            self.smaller.push(self.now.0.clone())
        }
        self.done.push(d);
        if let Some(n) = self.queue.pop_front() {
            self.now = n;
            self.start()
        }
    }
    pub fn stop(&mut self) {
        self.queue.clear();
        self.p.stop.store(true, Relaxed)
    }
}
fn name(p: &str) -> &str {
    p.trim_end_matches('\\').rsplit('\\').next().unwrap_or(p)
}
fn failed(t: &Task, e: &str) -> Done {
    let n = name(&t.0);
    let title = if t.1 {
        trf!("Nie wypakowałem: {n}", "Not extracted: {n}")
    } else {
        trf!("Nie skompresowałem: {n}", "Not compressed: {n}")
    };
    let mut c = e.chars();
    let e = c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect());
    let kept = tr!("Oryginał jest nietknięty.", "The original is untouched.").to_string();
    Done { title, lines: vec![(e, TX), (kept, DIM)], err: true, path: None, smaller: false }
}
fn stopped(t: &Task) -> Done {
    let text = tr!(
        "Oryginał jest nietknięty, a niedokończone pliki zniknęły.",
        "The original is untouched and the unfinished files are gone."
    );
    Done {
        title: trf!("Zatrzymane: {}", "Stopped: {}", name(&t.0)),
        lines: vec![(text.into(), TX)],
        err: false,
        path: None,
        smaller: false,
    }
}
fn packed(src: &str, p: &Exec) -> Done {
    let t = (src.to_string(), false);
    let r = match px_plan::pack(src, p) {
        Ok(r) => r,
        Err(None) => return stopped(&t),
        Err(Some(e)) => return failed(&t, &e),
    };
    // dowiązania mogą nie wrócić z archiwum, więc wtedy program nie podsuwa usunięcia oryginału
    let smaller = r.links == 0 && less(r.before, r.after) >= LEAST;
    let mut lines = vec![
        saved(r.before, r.after),
        (tr!("Oryginał został na swoim miejscu.", "The original stayed in its place.").into(), TX),
    ];
    if r.links > 0 {
        lines.push((
            trf!(
                "Dowiązania w archiwum: {}. Po wypakowaniu nie wrócą te, które prowadzą poza ten folder, a jeśli Windows nie pozwala ich tworzyć, żadne.",
                "Links in the archive: {}. Extracting does not bring back links that lead outside this folder, or any links if Windows does not allow them.",
                r.links
            ),
            HIT,
        ))
    }
    lines.push((
        tr!(
            "Archiwum nie przechowuje uprawnień, atrybutów ani dodatkowych strumieni NTFS.",
            "The archive does not keep permissions, attributes or extra NTFS streams."
        )
        .into(),
        DIM,
    ));
    Done {
        title: trf!("Skompresowane: {}", "Compressed: {}", name(&r.path)),
        lines,
        err: false,
        path: Some(r.path),
        smaller,
    }
}
/// Od tylu procent mniej archiwum naprawdę oszczędza miejsce.
const LEAST: u128 = 3;
fn less(before: u64, after: u64) -> u128 {
    100 - (after as u128 * 100).div_ceil(before.max(1) as u128).min(100)
}
/// Rozmiar przed i po. Dane, które się nie kurczą, dostają zdanie wprost zamiast „0% mniej”.
fn saved(before: u64, after: u64) -> (String, Color32) {
    let (b, a) = (fmt_size(before), fmt_size(after));
    let less = less(before, after);
    if less >= LEAST {
        (trf!("{b} → {a}, o {less}% mniej", "{b} → {a}, {less}% less"), WH)
    } else {
        (
            trf!(
                "{b} → {a}. Te dane prawie się nie zmniejszają: zwykle są już skompresowane albo zaszyfrowane.",
                "{b} → {a}. This data hardly shrinks: it is usually already compressed or encrypted."
            ),
            HIT,
        )
    }
}
fn unpacked(arc: &str, p: &Exec) -> Done {
    let t = (arc.to_string(), true);
    let r = match px_plan::unpack(arc, p) {
        Ok(r) => r,
        Err(None) => return stopped(&t),
        Err(Some(e)) => return failed(&t, &e),
    };
    let files = trn!(r.files, "plik", "pliki", "plików"; "file", "files");
    let mut lines = vec![(format!("{} {files}, {}", fmt_num(r.files), fmt_size(r.bytes)), WH)];
    if let Some(l) = r.links.first() {
        lines.push((
            trf!(
                "Pominięte dowiązania: {}, np. {l}. Prowadzą poza folder albo Windows na nie nie pozwala.",
                "Skipped links: {}, e.g. {l}. They lead outside the folder or Windows does not allow them.",
                r.links.len()
            ),
            HIT,
        ))
    }
    lines.push((tr!("Archiwum zostało na swoim miejscu.", "The archive stayed in its place.").into(), TX));
    Done {
        title: trf!("Wypakowane: {}", "Extracted: {}", name(&r.path)),
        lines,
        err: false,
        path: Some(r.path),
        smaller: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_plainly_when_data_does_not_shrink() {
        assert!(saved(100 << 20, 20 << 20).0.contains("o 80% mniej"));
        for after in [98 << 20, 100 << 20, 101 << 20] {
            let s = saved(100 << 20, after).0;
            assert!(s.contains("prawie się nie zmniejszają") && !s.contains('%'), "{s}");
        }
        saved(0, 60); // pusty plik
    }
    #[test]
    fn card_says_how_many_links_the_archive_holds() {
        let d = std::env::temp_dir().join(format!("pixtree-arc-links-{}", std::process::id()));
        std::fs::create_dir_all(d.join("cold-storage\\snapshots")).unwrap();
        let s = d.join("cold-storage").to_string_lossy().into_owned();
        let lines = || packed(&s, &Exec::default()).lines.into_iter().map(|l| l.0).collect::<Vec<_>>().join(" ");
        assert!(!lines().contains("Dowiązania"));
        let link = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J", &format!("{s}\\link"), &format!("{s}\\snapshots")])
            .output();
        assert!(link.unwrap().status.success() && lines().contains("Dowiązania w archiwum: 1."));
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn queue_runs_in_order_and_one_error_does_not_stop_it() {
        let d = std::env::temp_dir().join(format!("pixtree-arc-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let at = |n: &str| d.join(n).to_string_lossy().into_owned();
        std::fs::write(at("syslog.txt"), "telemetry ".repeat(1000)).unwrap();
        let v = [at("brak"), at("syslog.txt"), at("syslog.txt.pxt")];
        let mut a = Archive::new(v.iter().map(|p| (p.clone(), p.ends_with(".pxt"))).collect()).unwrap();
        while a.runs() {
            std::thread::sleep(std::time::Duration::from_millis(5));
            a.poll()
        }
        assert_eq!(a.done.iter().map(|d| d.err).collect::<Vec<_>>(), [true, false, false]);
        assert_eq!(a.fresh, [at("syslog.txt.pxt"), at("syslog (2).txt")]);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
