//! Szukanie, typy plików, największe pliki, duplikaty, eksport, układ treemapy i test wydajności.
use px_core::Id;
use std::sync::{
    atomic::{AtomicBool, AtomicU64},
    Mutex,
};

mod bench;
mod csv;
mod dup;
mod find;
mod map;
pub use bench::bench;
pub use csv::export_csv;
pub use dup::duplicates;
pub use find::{category, ext, largest, search, types};
pub use map::treemap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Cat {
    Video,
    Image,
    Audio,
    Code,
    Archive,
    Data,
    App,
    System,
    Other,
}

/// `ext` małymi literami, "" = bez rozszerzenia
#[derive(Clone, Debug, PartialEq)]
pub struct TypeRow {
    pub ext: String,
    pub cat: Cat,
    pub size: u64,
    pub files: u64,
}

#[derive(Default)]
pub struct DupProgress {
    pub done: AtomicU64,
    pub total: AtomicU64,
    pub cancel: AtomicBool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
/// Kafelek do narysowania, w kolejności malowania (folder przed zawartością).
#[derive(Clone, Copy, Debug)]
pub struct Tile {
    pub id: Id,
    pub r: Rect,
    pub depth: u16,
    /// folder z paskiem tytułu o wysokości `HEAD`
    pub header: bool,
    /// zbiorczy kafelek drobnicy w folderze `id`
    pub rest: bool,
}
pub const HEAD: f32 = 17.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Test {
    SeqRead,
    SeqWrite,
    Rand1M,
    Rand64K,
    Rand4K,
    RandWrite4K,
}
pub const TESTS: [Test; 6] =
    [Test::SeqRead, Test::SeqWrite, Test::Rand1M, Test::Rand64K, Test::Rand4K, Test::RandWrite4K];
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BenchResult {
    /// MB/s (10^6) w kolejności TESTS; None = nie zrobiono
    pub mbs: [Option<f32>; 6],
    /// średni czas odczytu losowego 64 KB
    pub access_ms: Option<f32>,
    pub when: u64,
}
#[derive(Default)]
pub struct BenchProgress {
    pub cancel: AtomicBool,
    /// indeks w TESTS
    pub step: AtomicU64,
    /// próbki na żywo: (indeks testu, sekunda od startu, MB/s)
    pub samples: Mutex<Vec<(u8, f32, f32)>>,
    pub written: AtomicU64,
    pub result: Mutex<BenchResult>,
}
