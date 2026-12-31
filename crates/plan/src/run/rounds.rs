//! Kopia jednego elementu doprowadzana rundami do zgodności z oryginałem, który może się w tym czasie zmieniać.
use super::{
    bad,
    copy::{copy_all, finish_dirs, flush, How},
    files::del_listed,
    hook,
    list::{diff, list, only, sums, Ent, K},
    wait, Fail, Res,
};
use crate::{path::show, sys, Exec, Why};
use px_core::trf;
use std::collections::{HashMap, HashSet};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;

/// Ile razy wolno skopiować ponownie to, co zmieniło się w trakcie.
const ROUNDS: u32 = 3;

pub(super) fn changed(x: String) -> Fail {
    Fail::Msg(
        Why::Changed,
        trf!("oryginał zmienił się w trakcie kopiowania: {x}", "the original changed during copying: {x}"),
    )
}
/// Otwarcie pliku, który jest tylko w chmurze, zaczęłoby go pobierać.
pub(super) fn cloud(e: &Ent, at: &Path) -> Res<()> {
    if e.kind != K::File || e.meta.file_attributes() & 0x0044_1000 == 0 {
        return Ok(());
    }
    let text = trf!(
        "plik jest tylko w chmurze, najpierw pobierz go na dysk: {}",
        "the file is only in the cloud, download it first: {}",
        show(at)
    );
    Err(Fail::Msg(Why::Cloud, text))
}
fn lost(at: &Path, ads: &[sys::Stream]) -> Fail {
    let n = ads
        .iter()
        .map(|x| x.0.to_string_lossy().trim_start_matches(':').trim_end_matches(":$DATA").to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let text = trf!(
        "dysk docelowy nie zachowa dodatkowych danych ({n}) zapisanych w: {}. Przenieś to na dysk NTFS",
        "the target drive cannot keep the extra data ({n}) stored in: {}. Move it to an NTFS drive",
        show(at)
    );
    Fail::Msg(Why::Unfit, text)
}
pub(super) struct Copying<'a> {
    s: &'a Path,
    part: &'a Path,
    dst: &'a str,
    how: How,
    /// czy dysk docelowy zna dodatkowe strumienie
    named: bool,
    p: &'a Exec,
    /// oryginał, jakiemu odpowiada kopia
    pub l: Vec<Ent>,
    /// spis gotowej kopii
    pub copy: Vec<Ent>,
    todo: Vec<Ent>,
    left: u32,
}
impl<'a> Copying<'a> {
    pub fn new(s: &'a Path, part: &'a Path, dst: &'a str, how: How, named: bool, p: &'a Exec) -> Res<Self> {
        let mut c = Copying { s, part, dst, how, named, p, l: list(s, p)?, copy: vec![], todo: vec![], left: ROUNDS };
        let mut l = std::mem::take(&mut c.l);
        c.ready(&mut l)?;
        (c.todo, c.l) = (l.clone(), l);
        Ok(c)
    }
    /// Sprawdza każdy wpis przed kopiowaniem i zapamiętuje strumienie, o które musimy zadbać sami.
    fn ready(&self, l: &mut [Ent]) -> Res<()> {
        let (keep, ntfs, named) = (self.how.keep, self.how.ntfs, self.named);
        for e in l {
            let at = e.at(self.s);
            cloud(e, &at)?;
            // lepiej dowiedzieć się o blokadzie przed kopiowaniem niż po godzinie
            if !keep {
                sys::probe(&at).map_err(|x| bad(x, &at))?
            }
            // na NTFS strumienie plików kopiuje sam system, strumienie folderów zawsze my
            if e.kind == K::Dir && (named || !keep) || e.kind == K::File && !ntfs && !keep {
                e.ads = sys::streams(&at).map_err(|x| bad(x, &at))?;
                if !named && !e.ads.is_empty() {
                    return Err(lost(&at, &e.ads));
                }
            }
        }
        Ok(())
    }
    /// Pierwsza runda kopiuje wszystko, następne tylko to, co się zmieniło. Na końcu kopia jest cała i utrwalona.
    pub fn fill(&mut self) -> Res<()> {
        loop {
            copy_all(&std::mem::take(&mut self.todo), self.s, self.part, &self.how, self.p)?;
            hook("skopiowane");
            *self.p.current.lock().unwrap() = trf!("Sprawdzanie kopii: {}", "Checking the copy: {}", self.dst);
            let now = list(self.s, self.p)?;
            let x = diff(&self.l, &now, true).map_or_else(|| self.dir_streams(), |x| Ok(Some(x)))?;
            let Some(x) = x else { break };
            if !self.again() {
                return Err(changed(x));
            }
            self.drop_old(now)?
        }
        finish_dirs(&self.l, self.part)?;
        self.copy = list(self.part, self.p)?;
        // daty kopii są pewne tylko na NTFS
        if let Some(x) = diff(&self.l, &self.copy, self.how.ntfs) {
            let text = trf!("kopia różni się od oryginału: {x}", "the copy differs from the original: {x}");
            return Err(Fail::Msg(Why::Differs, text));
        }
        for e in self.l.iter().filter(|e| e.kind == K::File && !e.ads.is_empty()) {
            let b = e.at(self.part);
            let got = sys::streams(&b).map_err(|x| bad(x, &b))?;
            if !e.ads.iter().all(|x| got.contains(x)) {
                return Err(lost(&e.at(self.s), &e.ads));
            }
        }
        // każdy plik jest już zapisany, więc jedno opróżnienie pamięci dysku utrwala wszystkie
        match self.l.iter().rfind(|e| e.kind == K::File) {
            Some(e) if self.how.safe => flush(&e.at(self.part), true),
            _ => Ok(()),
        }
    }
    /// Kopiuje strumienie folderów. Ich zmiany nie widać w spisie, więc od razu porównuje treść i zwraca folder,
    /// w którym ktoś właśnie pisał.
    fn dir_streams(&mut self) -> Res<Option<String>> {
        if !self.named && self.how.keep {
            return Ok(None);
        }
        for e in self.l.iter_mut().filter(|e| e.kind == K::Dir) {
            wait(self.p)?;
            let (a, b) = (e.at(self.s), e.at(self.part));
            let read = |p: &Path| sys::streams(p).map_err(|x| bad(x, p));
            // folder albo strumień zdążył zniknąć: to też zmiana, więc poprawi ją następna runda
            let away = |r: &Res<_>| matches!(r, Err(Fail::Msg(Why::Changed, _)));
            let now = read(&a);
            if away(&now) {
                return Ok(Some(e.label()));
            }
            e.ads = now?;
            if !self.named && !e.ads.is_empty() {
                return Err(lost(&a, &e.ads));
            }
            // w następnej rundzie kopia ma już strumienie z poprzedniej
            let was = if self.named { read(&b)? } else { vec![] };
            if was == e.ads {
                continue;
            }
            hook("strumienie");
            let copy = || {
                sys::set_attrs(&b, 0)?; // kopia z poprzedniej rundy może być już tylko do odczytu
                was.iter().try_for_each(|x| sys::del_stream(&b, &x.0))?;
                e.ads.iter().try_for_each(|x| sys::copy_stream(&a, &b, &x.0))
            };
            let r = copy();
            let now = read(&a);
            if away(&now) || now? != e.ads {
                return Ok(Some(e.label()));
            }
            r.map_err(|x| bad(x, &b))?;
            if read(&b)? != e.ads {
                return Err(lost(&a, &e.ads));
            }
        }
        Ok(None)
    }
    /// Pierwszy folder w `root`, którego strumienie są inne niż skopiowane.
    pub fn other_streams(&self, root: &Path) -> Res<Option<String>> {
        for e in self.l.iter().filter(|e| e.kind == K::Dir) {
            let at = e.at(root);
            if sys::streams(&at).map_err(|x| bad(x, &at))? != e.ads {
                return Ok(Some(e.label()));
            }
        }
        Ok(None)
    }
    /// Zużywa jedną z dodatkowych rund.
    pub fn again(&mut self) -> bool {
        let more = self.left > 0;
        self.left = self.left.saturating_sub(1);
        more
    }
    /// Z kopii znika to, czego oryginał już nie ma albo co ma inne; nowy stan idzie do skopiowania.
    fn drop_old(&mut self, mut now: Vec<Ent>) -> Res<()> {
        let (mut gone, mut new) = (only(&self.l, &now), only(&now, &self.l));
        self.ready(&mut new)?;
        let names: HashSet<PathBuf> = gone.iter().map(|e| e.rel.clone()).collect();
        let old: Vec<Ent> = list(self.part, self.p)?.into_iter().filter(|e| names.contains(&e.rel)).collect();
        // Ta praca jest do zrobienia jeszcze raz, więc postęp się cofa. Pliku nieskopiowanego nie ma ani w kopii, ani w postępie.
        let copied: HashSet<&Path> = old.iter().map(|e| e.rel.as_path()).collect();
        gone.retain(|e| copied.contains(e.rel.as_path()));
        let (bytes, files) = sums(&gone);
        self.p.done.fetch_sub(bytes, Relaxed);
        self.p.files.fetch_sub(files, Relaxed);
        self.p.checked.fetch_sub(if self.how.check { bytes } else { 0 }, Relaxed);
        if let Some(e) = del_listed(self.part, &old) {
            return Err(e.into());
        }
        // niezmienione wpisy zachowują strumienie policzone na początku
        let mut ads: HashMap<PathBuf, _> =
            self.l.drain(..).chain(new.iter().cloned()).map(|e| (e.rel, e.ads)).collect();
        for e in &mut now {
            e.ads = ads.remove(&e.rel).unwrap_or_default()
        }
        (self.l, self.todo) = (now, new);
        Ok(())
    }
}
