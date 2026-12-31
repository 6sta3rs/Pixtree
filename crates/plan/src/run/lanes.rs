//! Tory: która operacja rusza następna i co może biec obok niej.
use super::{
    load::{space, Load},
    wait, Fail, Res,
};
use crate::{hist::Book, plan::Graph, sys, Exec, Op, Opts, Report, Status, Why};
use px_core::{tr, trf};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{
    atomic::{AtomicUsize, Ordering::Relaxed},
    Arc, Condvar, Mutex, MutexGuard,
};
use std::time::{Duration, Instant};

/// Ile operacji najwyżej naraz. Zmieniają to tylko testy i pomiary; 1 daje wykonanie po kolei.
pub static LANES: AtomicUsize = AtomicUsize::new(4);
/// Czy ponawiać na końcu; wyłączane w testach, które badają jedną próbę.
#[cfg(test)]
pub static RETRY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// Tyle czeka ponowienie, gdy w międzyczasie nic innego się nie działo.
const AGAIN: Duration = Duration::from_secs(if cfg!(test) { 0 } else { 3 });

pub(super) struct Run {
    ready: BTreeSet<((u8, u64), usize)>,
    /// na ile operacji każda jeszcze czeka
    wait: Vec<usize>,
    busy: Vec<usize>,
    ok: HashSet<usize>,
    /// nieudane przez coś, co mogło minąć: jeszcze raz, gdy skończy się reszta
    later: Vec<usize>,
    again: HashSet<usize>,
    /// kiedy skończyła się ostatnia operacja
    ended: Option<Instant>,
    /// kopie i foldery, usunięte na stałe, do cofnięcia (Kosz i przeniesienia razem, bo liczy się kolejność)
    pub books: Vec<Book>,
    pub rep: Report,
}
pub(super) struct Work<'a> {
    pub ops: &'a [Op],
    pub o: Opts,
    pub p: &'a Exec,
    pub g: Graph,
    pub load: Vec<Load>,
    pub run: Mutex<Run>,
    bell: Condvar,
}
/// Udana operacja: opis, bajty, pliki do doliczenia, zwolnione miejsce.
pub(super) type Did = (String, u64, u64, u64);

pub(super) fn say(p: &Exec, t: String, e: bool) {
    p.log.lock().unwrap().push((sys::clock(), t, e))
}
impl<'a> Work<'a> {
    pub fn new(ops: &'a [Op], o: Opts, p: &'a Exec, g: Graph, load: Vec<Load>) -> Self {
        let mut wait = vec![0; ops.len()];
        g.after.iter().flatten().for_each(|&k| wait[k] += 1);
        let run = Run {
            ready: (0..ops.len()).filter(|&i| wait[i] == 0).map(|i| (load[i].rank, i)).collect(),
            wait,
            busy: vec![],
            ok: HashSet::new(),
            later: vec![],
            again: HashSet::new(),
            ended: None,
            books: (0..3).map(|_| Book::new(tr!("Ty", "You"))).collect(),
            rep: Report::default(),
        };
        Work { ops, o, p, g, load, run: Mutex::new(run), bell: Condvar::new() }
    }
    pub fn lock(&self) -> MutexGuard<'_, Run> {
        self.run.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Operacja, której nie wolno zacząć.
    pub fn refuse(&self, i: usize, w: Why, m: String) {
        let mut r = self.lock();
        r.ready.remove(&(self.load[i].rank, i));
        self.fail(i, w, m, &mut r);
        self.leave(i, &mut r)
    }
    /// Jeden tor: bierze kolejne operacje, które nie kłócą się z trwającymi.
    pub fn lane(&self) {
        while let Some(i) = self.next() {
            let q = Arc::new(self.p.lane());
            self.p.lanes.lock().unwrap().push((i, q.clone()));
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.one(i, &q)))
                .unwrap_or_else(|_| Err(tr!("błąd programu", "program error").to_string().into()));
            self.end(i, &q, r);
            self.bell.notify_all()
        }
        self.bell.notify_all()
    }
    fn next(&self) -> Option<usize> {
        loop {
            // pauza bywa ostatnią rzeczą przed wyłączeniem komputera, więc najpierw droga powrotna, bez czekania na swoją sekundę
            while self.p.pause.load(Relaxed) && !self.p.stop.load(Relaxed) {
                self.save(&mut self.lock(), true);
                std::thread::sleep(Duration::from_millis(50))
            }
            wait(self.p).ok()?;
            let mut r = self.lock();
            while let Some(x) = self.pick(&r) {
                r.ready.remove(&x);
                let i = x.1;
                if let Some(&j) = self.g.hard[i].iter().find(|j| !r.ok.contains(j)) {
                    let m = trf!(
                        "pominięto {}, bo nie udała się wcześniejsza operacja na {}",
                        "skipped {}, because an earlier operation on {} failed",
                        self.ops[i].src,
                        self.ops[j].src
                    );
                    self.fail(i, Why::Held, m, &mut r);
                    self.leave(i, &mut r);
                    continue;
                }
                r.busy.push(i);
                self.p.status.lock().unwrap()[i] = Status::Running;
                return Some(i);
            }
            if r.busy.is_empty() && r.ready.is_empty() {
                if r.later.is_empty() {
                    return None;
                }
                if r.ended.is_none_or(|t| t.elapsed() >= AGAIN) {
                    for i in std::mem::take(&mut r.later) {
                        r.again.insert(i);
                        r.ready.insert((self.load[i].rank, i));
                    }
                    continue;
                }
            }
            // skończone przeniesienie trafia do historii od razu, a nie po długiej kopii obok: awaria zgubiłaby drogę powrotną
            self.save(&mut r, false);
            // krótko, bo stop i pauza nie dzwonią
            drop(self.bell.wait_timeout(r, Duration::from_millis(100)))
        }
    }
    /// Zapis historii: zaległości najwyżej raz na sekundę albo, na końcu, wszystko.
    pub fn save(&self, r: &mut Run, all: bool) {
        for b in &mut r.books {
            if let Some(e) = if all { b.flush() } else { b.tick() } {
                say(self.p, e, true)
            }
        }
    }
    /// Pierwsza z kolejki, którą wolno zacząć obok trwających. Gdy nic nie trwa, zawsze jakaś jest.
    fn pick(&self, r: &Run) -> Option<((u8, u64), usize)> {
        let clash = |l: &Load, &b: &usize| {
            let k = &self.load[b];
            // dwa usuwania do Kosza i tak czekałyby na siebie w `bin`
            l.bin && k.bin || l.heavy && k.heavy && k.disks.iter().any(|d| l.disks.contains(d))
        };
        // o wolne miejsce pytamy raz na dysk: przy tysiącu kopii, które się nie mieszczą, pytanie o każdą trwało minutę
        let mut free: HashMap<String, Option<u64>> = HashMap::new();
        let mut room = |l: &Load| {
            let Some(v) = &l.fills else { return true };
            let free = free.entry(v.id.clone()).or_insert_with(|| self.free(v, r));
            free.is_none_or(|f| f >= l.size.0 + l.size.1 * 4096)
        };
        let mut queue = r.ready.iter().copied();
        let fits = queue.find(|x| {
            let l = &self.load[x.1];
            !r.busy.iter().any(|b| clash(l, b)) && room(l)
        });
        // nic się nie mieści i nic już miejsca nie zwolni: `transfer` poda dokładny błąd
        fits.or_else(|| r.ready.first().copied().filter(|_| r.busy.is_empty()))
    }
    /// Wolne miejsce na dysku po odjęciu tego, co jeszcze zapiszą trwające kopie.
    fn free(&self, v: &sys::Vol, r: &Run) -> Option<u64> {
        let lanes = self.p.lanes.lock().unwrap();
        let soon = |&b: &usize| {
            let k = &self.load[b];
            let got = lanes.iter().find(|x| x.0 == b).map_or(0, |x| x.1.done.load(Relaxed));
            if k.fills.as_ref().is_some_and(|x| x.id == v.id) {
                k.size.0.saturating_sub(got)
            } else {
                0
            }
        };
        space(&v.root).map(|f| f.saturating_sub(r.busy.iter().map(soon).sum()))
    }
    fn fail(&self, i: usize, w: Why, m: String, r: &mut Run) {
        self.p.errors.fetch_add(1, Relaxed);
        say(self.p, trf!("Błąd: {m}", "Error: {m}"), true);
        r.rep.failed.push((self.ops[i].src.clone(), m.clone()));
        self.p.status.lock().unwrap()[i] = Status::Failed(w, m)
    }
    /// Operacja skończona na dobre: rusza to, co na nią czekało.
    fn leave(&self, i: usize, r: &mut Run) {
        for &k in &self.g.after[i] {
            r.wait[k] -= 1;
            if r.wait[k] == 0 && self.p.status.lock().unwrap()[k] == Status::Waiting {
                r.ready.insert((self.load[k].rank, k));
            }
        }
    }
    fn end(&self, i: usize, q: &Exec, res: Res<Did>) {
        let mut r = self.lock();
        r.busy.retain(|x| *x != i);
        r.ended = Some(Instant::now());
        self.p.made.lock().unwrap().append(&mut q.made.lock().unwrap());
        let mut real = self.load[i].size.0;
        let mut left = true;
        match res {
            Ok((t, bytes, files, freed)) => {
                r.rep.done += 1;
                r.rep.freed += freed;
                real = bytes;
                r.ok.insert(i);
                q.files.fetch_add(files, Relaxed);
                say(self.p, t, false);
                self.p.status.lock().unwrap()[i] = Status::Done
            }
            Err(Fail::Msg(Why::Locked | Why::Changed | Why::Space, m)) if retry() && !r.again.contains(&i) => {
                say(self.p, trf!("Spróbuję jeszcze raz na końcu: {m}", "Will try again at the end: {m}"), true);
                self.p.status.lock().unwrap()[i] = Status::Waiting;
                r.later.push(i);
                left = false
            }
            Err(Fail::Msg(w, m)) => self.fail(i, w, m, &mut r),
            Err(Fail::Stopped) => {
                let src = &self.ops[i].src;
                let t =
                    trf!("Zatrzymano: {src}. Oryginał jest nietknięty", "Stopped: {src}. The original is untouched");
                say(self.p, t, true);
                self.p.status.lock().unwrap()[i] = Status::Skipped
            }
        }
        // jedna blokada, żeby `now` nie policzyło operacji dwa razy ani wcale
        let mut lanes = self.p.lanes.lock().unwrap();
        lanes.retain(|x| x.0 != i);
        if left {
            // rozmiary mogły się zmienić od początku (np. usunięty wcześniej podfolder)
            self.p.total.fetch_add(real, Relaxed);
            self.p.total.fetch_sub(self.load[i].size.0, Relaxed);
            self.p.done.fetch_add(real, Relaxed);
            self.p.files.fetch_add(q.files.load(Relaxed), Relaxed);
            self.p.checked.fetch_add(q.checked.load(Relaxed), Relaxed);
        }
        drop(lanes);
        self.save(&mut r, false);
        if left {
            self.leave(i, &mut r)
        }
    }
}
fn retry() -> bool {
    #[cfg(test)]
    return RETRY.load(Relaxed);
    #[cfg(not(test))]
    true
}
