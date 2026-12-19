//! Szukanie, typy plików, największe pliki, duplikaty, eksport, układ treemapy i test wydajności.
use px_core::{Id, Tree};
use std::sync::{atomic::{AtomicBool, AtomicU64}, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Cat { Video, Image, Audio, Code, Archive, Data, App, System, Other }
pub fn category(_name: &str) -> Cat { Cat::Other }

/// Zapytanie: "node_modules" (dokładna nazwa, gdy istnieje taki folder, inaczej fragment), "*.mp4", ">1GB", "<10MB", "ext:zip",
/// "dir:" / "file:"; człony łączone spacją = i. Trafienie w folder zatrzymuje szukanie w jego wnętrzu.
pub fn search(_t: &Tree, _query: &str) -> Result<Vec<Id>, String> { Ok(vec![]) }

#[derive(Clone, Debug, PartialEq)]
pub struct TypeRow { pub ext: String, pub cat: Cat, pub size: u64, pub files: u64 }
pub fn types(_t: &Tree, _from: Id) -> Vec<TypeRow> { vec![] }
pub fn largest(_t: &Tree, _from: Id, _n: usize) -> Vec<Id> { vec![] }

#[derive(Default)]
pub struct DupProgress { pub done: AtomicU64, pub total: AtomicU64, pub cancel: AtomicBool }
/// Grupy identycznych plików (rozmiar, potem początek, potem pełny skrót), od największej straty miejsca.
pub fn duplicates(_t: &Tree, _from: Id, _min: u64, _p: &DupProgress) -> Vec<Vec<Id>> { vec![] }

pub fn export_csv(_t: &Tree, _from: Id, _out: &std::path::Path) -> Result<u64, String> { Ok(0) }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
/// Kafelek do narysowania, w kolejności malowania (folder przed zawartością).
#[derive(Clone, Copy, Debug)]
pub struct Tile { pub id: Id, pub r: Rect, pub depth: u16, /// folder z paskiem tytułu o wysokości `HEAD`
    pub header: bool, /// zbiorczy kafelek drobnicy w folderze `id`
    pub rest: bool }
pub const HEAD: f32 = 17.0;
/// Squarified treemap. `min`: kafelki o boku mniejszym są łączone w jeden `rest`.
pub fn treemap(_t: &Tree, _root: Id, _area: Rect, _min: f32) -> Vec<Tile> { vec![] }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Test { SeqRead, SeqWrite, Rand1M, Rand64K, Rand4K, RandWrite4K }
pub const TESTS: [Test; 6] = [Test::SeqRead, Test::SeqWrite, Test::Rand1M, Test::Rand64K, Test::Rand4K, Test::RandWrite4K];
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BenchResult { /// MB/s (10^6) w kolejności TESTS; None = nie zrobiono
    pub mbs: [Option<f32>; 6], /// średni czas odczytu losowego 64 KB
    pub access_ms: Option<f32>, pub when: u64 }
#[derive(Default)]
pub struct BenchProgress { pub cancel: AtomicBool, /// indeks w TESTS
    pub step: AtomicU64, /// próbki na żywo: (indeks testu, sekunda od startu, MB/s)
    pub samples: Mutex<Vec<(u8, f32, f32)>>, pub written: AtomicU64, pub result: Mutex<BenchResult> }
/// Jeden plik tymczasowy `<root>pixtree-test.tmp`, zawsze usuwany (także po przerwaniu i błędzie). Bez pamięci podręcznej Windows.
/// `quick`: ok. 30 s, inaczej ok. 3 min.
pub fn bench(_root: &str, _quick: bool, _p: &BenchProgress) -> Result<BenchResult, String> { Err("brak".into()) }
