//! Wspólny model drzewa dysku. Reszta modułów (skan, plan, narzędzia, okno) opiera się tylko na tym.
mod format;
pub mod lang;
mod paths;
pub mod store;
pub mod tree;
pub use format::{fmt_dec, fmt_num, fmt_size, plural};
pub use paths::{data_dir, inside, norm};
pub use tree::*;

/// Pomiar etapów: z PIXTREE_PERF=1 wypisuje czas od poprzedniego wywołania.
pub fn lap(t: &mut std::time::Instant, what: &str) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ON.get_or_init(|| std::env::var_os("PIXTREE_PERF").is_some()) {
        eprintln!("  etap {what:28} {:8.1} ms", t.elapsed().as_secs_f64() * 1e3)
    }
    *t = std::time::Instant::now();
}
