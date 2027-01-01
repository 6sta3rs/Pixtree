//! Testy działają tylko w świeżych folderach `pixtree-test-*` w %TEMP%. Przeniesienia między dyskami badają dopiero,
//! gdy PIXTREE_TEST_FAR wskazuje folder na innym woluminie; bez tego żaden inny dysk nie jest ruszany.
mod changes;
mod failures;
mod fuzz;
mod history;
mod kept;
mod lanes;
mod lanes_more;
mod moves;
mod pack;
mod pack_bad;
mod protected;
mod recycle;
mod state;
mod streams;
mod text;
mod validate;

use crate::{
    path::*,
    run::{self, HOOK, LANES, RETRY, ROOM},
    undo::in_bin,
    *,
};
use px_core::{Builder, DIR};
use std::fs;
use std::os::windows::{
    fs::{MetadataExt, OpenOptionsExt},
    process::CommandExt,
};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicU32, Ordering::Relaxed},
    Arc, Mutex, MutexGuard, OnceLock,
};
use Kind::*;

static N: AtomicU32 = AtomicU32::new(0);
struct T(String, String, #[allow(dead_code)] MutexGuard<'static, ()>);
/// Folder na drugim dysku, wskazany przez tego, kto uruchamia testy.
fn far() -> Option<String> {
    std::env::var("PIXTREE_TEST_FAR").ok().filter(|d| !d.is_empty())
}
/// (folder w %TEMP%, folder na drugim dysku albo też w %TEMP%); testy na plikach idą po kolei, bo cofanie odmawia w trakcie cudzego planu
fn tmp() -> T {
    static ONE: Mutex<()> = Mutex::new(());
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    static HOME: OnceLock<()> = OnceLock::new();
    let base = real(&std::env::temp_dir().to_string_lossy());
    let id = format!("pixtree-test-{}-{}", std::process::id(), N.fetch_add(1, Relaxed));
    HOME.get_or_init(|| {
        let h = format!("{base}\\pixtree-test-home");
        let _ = fs::remove_dir_all(&h);
        std::env::set_var("PIXTREE_HOME", h)
    });
    let c = format!("{base}\\{id}");
    let d = far().map_or(format!("{base}\\{id}-d"), |f| format!("{f}\\{id}"));
    for x in [&c, &d] {
        fs::create_dir(x).unwrap()
    }
    T(c, d, one)
}
impl Drop for T {
    fn drop(&mut self) {
        for x in [&self.0, &self.1] {
            assert!(x.contains("pixtree-test-"));
            // wątek testu albo antywirus może jeszcze chwilę trzymać plik
            for _ in 0..50 {
                if fs::remove_dir_all(vp(x)).is_ok() || !there(x) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
        }
        unhook();
        *ROOM.lock().unwrap_or_else(|e| e.into_inner()) = None;
        LANES.store(4, Relaxed);
        RETRY.store(true, Relaxed)
    }
}
/// Po kolei i bez ponawiania, dla testów jednej próby.
fn one_try() {
    LANES.store(1, Relaxed);
    RETRY.store(false, Relaxed)
}
fn unhook() {
    *HOOK.lock().unwrap_or_else(|e| e.into_inner()) = None
}
fn on_hook(f: impl FnMut(&str) + Send + 'static) {
    *HOOK.lock().unwrap() = Some(Box::new(f))
}
/// Otwarty przez „inny program”: można czytać, nie można ruszyć.
fn hold(p: &str) -> fs::File {
    fs::OpenOptions::new().read(true).share_mode(1).open(p).unwrap()
}
impl Removed {
    fn ok(self) -> Option<u64> {
        assert!(self.err.is_none() && self.gone.iter().all(|g| *g), "{self:?}");
        self.id
    }
    fn bad(self) -> String {
        assert!(self.id.is_none() && !self.gone.contains(&true), "{self:?}");
        self.err.unwrap()
    }
}
impl T {
    fn c(&self, p: &str) -> String {
        format!("{}\\{p}", self.0)
    }
    fn d(&self, p: &str) -> String {
        format!("{}\\{p}", self.1)
    }
}
fn put(p: &str, t: impl AsRef<[u8]>) {
    fs::create_dir_all(vp(parent(p).unwrap())).unwrap();
    fs::write(vp(p), t).unwrap()
}
fn get(p: &str) -> String {
    fs::read_to_string(vp(p)).unwrap_or_else(|e| panic!("{p}: {e}"))
}
fn there(p: &str) -> bool {
    fs::symlink_metadata(vp(p)).is_ok()
}
fn op(kind: Kind, src: &str, dst: &str) -> Op {
    Op { kind, src: src.into(), dst: dst.into(), task: String::new() }
}
fn plan(ops: Vec<Op>) -> Plan {
    Plan { ops, tasks: vec![] }
}
const H: Opts = Opts { hash: true, permanent: true };
/// Czy wpis cofa przeniesienie, które zaczęło się w `from`.
fn back(e: &Entry, from: &str) -> bool {
    matches!(&e.undo, Undo::Steps(v) if v.iter().any(|s| matches!(s, Step::Back(_, f) if f == from)))
}
fn go(ops: Vec<Op>) -> (Report, Exec) {
    let e = Exec::default();
    let r = execute(&plan(ops), H, &e);
    (r, e)
}
fn junction(link: &str, to: &str) {
    assert!(std::process::Command::new("cmd")
        .raw_arg(format!("/c mklink /J \"{link}\" \"{to}\" >nul"))
        .status()
        .unwrap()
        .success())
}
/// Usuwa z Kosza to, co zostawił tam ten test: tylko elementy z jego własnego folderu.
fn sweep(t: &T) {
    let root = parent(&t.0).and_then(crate::plan::vol_of).unwrap().root;
    for d in fs::read_dir(format!("{root}$Recycle.Bin")).unwrap().flatten() {
        for e in fs::read_dir(d.path()).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            let Some(tail) = n.strip_prefix("$I") else { continue };
            let from = fs::read(e.path()).ok().and_then(|b| crate::undo::info(&b));
            if from.is_some_and(|f| [&t.0, &t.1].iter().any(|r| px_core::inside(&f.0, r))) {
                let data = d.path().join(format!("$R{tail}"));
                let _ = if data.is_dir() { fs::remove_dir_all(&data) } else { fs::remove_file(&data) };
                let _ = fs::remove_file(e.path());
            }
        }
    }
}
fn no_junk(d: &str) {
    for e in fs::read_dir(vp(d)).unwrap() {
        let n = e.unwrap().file_name().into_string().unwrap();
        assert!(!n.contains(".pixtree-"), "{n}")
    }
}
/// Wywołuje `f` raz, gdy wykonanie dojdzie do etapu `at`.
fn when(at: &'static str, f: impl FnOnce() + Send + 'static) {
    let mut f = Some(f);
    on_hook(move |s| {
        if s == at {
            if let Some(f) = f.take() {
                f()
            }
        }
    })
}
fn fails(r: &Report) -> String {
    r.failed.iter().map(|f| f.1.clone()).collect::<Vec<_>>().join("\n")
}
fn errors(p: &Plan) -> Vec<String> {
    p.validate(&[]).into_iter().filter(|i| i.level == Level::Error).map(|i| i.title).collect()
}
fn entry(has: &str) -> Entry {
    history().into_iter().find(|e| e.text.contains(has)).unwrap_or_else(|| panic!("brak wpisu {has}"))
}
