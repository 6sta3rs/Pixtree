use crate::{Cat, TypeRow};
use px_core::{Id, Node, Tree, LINK, ROOT};
use rayon::prelude::*;
use std::{
    cmp::Reverse,
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        OnceLock,
    },
};

const EXT_MAX: usize = 20;
/// Rozszerzenie bez kropki, w oryginalnej pisowni; "" gdy brak (".gitignore", "a. zdanie ze spacją").
pub fn ext(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((a, e)) if !a.is_empty() && e.len() <= EXT_MAX && !e.contains(' ') => e,
        _ => "",
    }
}
const CATS: [(Cat, &str); 8] = [
    (Cat::Video, "mp4 mkv mov webm avi wmv flv m4v mpg mpeg m2ts 3gp vob ogv mxf braw r3d"),
    (Cat::Image, "jpg jpeg png gif webp bmp tif tiff svg ico heic heif avif psd psb raw cr2 cr3 nef arw dng orf rw2 exr hdr tga dds jxl ai xcf kra icns"),
    (Cat::Audio, "mp3 wav flac ogg opus m4a aac wma aif aiff mid midi ape alac amr"),
    (Cat::Code, "js mjs cjs jsx ts mts cts tsx rs py pyi ipynb json jsonl json5 html htm css scss sass less map c h cc cpp cxx hpp hh cs java kt kts go rb php swift lua sh bash ps1 psm1 bat cmd sql xml yml yaml toml vue svelte astro dart scala r pl zig asm glsl hlsl wgsl graphql proto gradle cmake md mdx tcl ex exs hs clj vb vbs rst"),
    (Cat::Archive, "zip 7z rar pack tar gz tgz bz2 xz zst lz4 br cab msi msix msixbundle appx appxbundle msp msu iso img jar war whl nupkg vsix apk aab crate deb rpm dmg pkg esp asar lzma z cbz cbr obb rpf"),
    (Cat::Data, "vhdx vhd vmdk vdi qcow2 sqlite sqlite3 db db3 mdb accdb ldb bin csv tsv gguf ggml safetensors onnx pt pth ckpt pkl npy npz parquet arrow feather h5 hdf5 pak idx data ndjson wal sst pb tflite bak dump mdf ldf edb ost pst cache"),
    (Cat::App, "exe dll lib rlib rmeta pdb node pyd so dylib a o obj com scr ocx wasm pyc pyo class exp ilk ax efi"),
    (Cat::System, "sys dat esd wim nvph etl evtx log1 log2 blf regtrans-ms cat inf mui mum manifest pf cur ani ttf otf ttc fon drv cpl msc reg lnk swm sdi tlb nls pnf dmp"),
];
pub fn category(name: &str) -> Cat {
    static M: OnceLock<HashMap<&str, Cat>> = OnceLock::new();
    let m = M.get_or_init(|| CATS.iter().flat_map(|(c, s)| s.split(' ').map(|e| (e, *c))).collect());
    let (e, mut b) = (ext(name), [0; EXT_MAX]);
    let b = &mut b[..e.len()];
    b.copy_from_slice(e.as_bytes());
    b.make_ascii_lowercase();
    std::str::from_utf8(b).ok().and_then(|e| m.get(e)).copied().unwrap_or(Cat::Other)
}

/// Wynik gotowy do sortowania: od największego, potem wg numeru
type V = Vec<(Reverse<u64>, Id)>;
/// Równoległy `Tree::walk`: duże foldery po kolei, małe poddrzewa na wątkach. Nie wchodzi w dowiązania. Kolejność dowolna.
fn par_walk<A: Default + Send>(t: &Tree, from: Id, visit: impl Fn(&mut A, Id, &Node) -> bool + Sync) -> Vec<A> {
    let cut = (t.get(from).files / 1024).max(256);
    let (mut a, mut st, mut small) = (A::default(), vec![from], vec![]);
    while let Some(i) = st.pop() {
        let n = t.get(i);
        if n.files < cut {
            small.push(i);
            continue;
        }
        if !n.is_gone() && visit(&mut a, i, n) && n.flags & LINK == 0 {
            st.extend(t.kids(i))
        }
    }
    // paczki o podobnej liczbie plików, inaczej jeden wątek kończy długo po reszcie
    let (mut sum, part) = (0, t.get(from).files as u64 / 256 + 1);
    let packs: Vec<&[Id]> = small
        .chunk_by(|&i, _| {
            sum += t.get(i).files as u64 + 1;
            let go = sum < part;
            if !go {
                sum = 0
            }
            go
        })
        .collect();
    let mut v: Vec<A> = packs
        .into_par_iter()
        .with_max_len(1)
        .map(|c| {
            let mut a = A::default();
            for &i in c {
                t.walk(i, &mut |i, n| visit(&mut a, i, n) && n.flags & LINK == 0)
            }
            a
        })
        .collect();
    v.push(a);
    v
}

fn lower<'a>(s: &str, b: &'a mut String) -> &'a str {
    b.clear();
    if s.is_ascii() {
        b.push_str(s);
        b.make_ascii_lowercase()
    } else {
        b.extend(s.chars().flat_map(char::to_lowercase))
    }
    b
}
fn contains(h: &str, n: &str) -> bool {
    let (h, n) = (h.as_bytes(), n.as_bytes());
    h.len() >= n.len() && (0..=h.len() - n.len()).any(|i| h[i] == n[0] && h[i..i + n.len()] == *n)
}
/// `*` = cokolwiek, `?` = jeden znak
fn glob(p: &str, s: &str) -> bool {
    let (p, s) = (p.as_bytes(), s.as_bytes());
    let next = |mut i: usize| {
        i += 1;
        while i < s.len() && s[i] & 0xC0 == 0x80 {
            i += 1
        }
        i
    };
    let (mut i, mut j, mut back) = (0, 0, None);
    while j < s.len() {
        match p.get(i) {
            Some(b'*') => {
                i += 1;
                back = Some((i, j))
            }
            Some(b'?') => {
                i += 1;
                j = next(j)
            }
            Some(&c) if c == s[j] => {
                i += 1;
                j += 1
            }
            _ => match back {
                Some((a, b)) => {
                    i = a;
                    j = next(b);
                    back = Some((a, j))
                }
                None => return false,
            },
        }
    }
    p[i..].iter().all(|&c| c == b'*')
}

struct Query {
    words: Vec<String>,
    globs: Vec<String>,
    exts: Vec<String>,
    lo: u64,
    hi: u64,
    dir: Option<bool>,
}
fn bytes(s: &str) -> Option<u64> {
    let s = s.trim_start_matches('=').replace(',', ".");
    let (n, u) = s.split_at(s.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(s.len()));
    let k = match u {
        "" | "b" => 0,
        "k" | "kb" => 1,
        "m" | "mb" => 2,
        "g" | "gb" => 3,
        "t" | "tb" => 4,
        _ => return None,
    };
    Some((n.parse::<f64>().ok()? * 1024f64.powi(k)) as u64)
}
fn parse(q: &str) -> Result<Query, String> {
    let mut r = Query { words: vec![], globs: vec![], exts: vec![], lo: 0, hi: u64::MAX, dir: None };
    let q = q.to_lowercase().replace('"', " ");
    let mut it = q.split_whitespace().peekable();
    while let Some(w) = it.next() {
        if let Some(n) = w.strip_prefix(['>', '<']) {
            let mut n = n.to_string();
            let digit = |c: char| c.is_ascii_digit();
            // "> 1 GB" = ">1GB"
            if n.trim_start_matches('=').is_empty() {
                if let Some(x) = it.next_if(|x| x.starts_with(digit)) {
                    n += x
                }
            }
            if n.ends_with(digit) {
                if let Some(x) = it.next_if(|x| matches!(*x, "b" | "kb" | "mb" | "gb" | "tb")) {
                    n += x
                }
            }
            let b = bytes(&n).ok_or_else(|| format!("Zły rozmiar „{w}”. Wpisz np. >1GB albo <10MB"))?;
            let eq = n.starts_with('=') as u64;
            if w.starts_with('>') {
                r.lo = r.lo.max(b.saturating_add(1 - eq))
            } else {
                r.hi = r.hi.min(b.saturating_add(eq).checked_sub(1).ok_or("Rozmiar musi być większy od zera")?)
            }
            continue;
        }
        let w = match w.split_once(':') {
            None => w,
            Some(("ext", e)) => {
                let n = r.exts.len();
                r.exts.extend(
                    e.split([',', ';'])
                        .map(|e| e.trim_start_matches(['*', '.']))
                        .filter(|e| !e.is_empty())
                        .map(String::from),
                );
                if r.exts.len() == n {
                    return Err("Podaj rozszerzenie, np. ext:zip".into());
                }
                continue;
            }
            Some((k @ ("dir" | "file"), x)) => {
                if r.dir.is_some_and(|d| d != (k == "dir")) {
                    return Err("Wybierz dir: albo file:, nie oba".into());
                }
                r.dir = Some(k == "dir");
                x
            }
            Some((k, _)) if k.len() > 1 => return Err(format!("Nie znam „{k}:”. Użyj ext:, dir: albo file:")),
            _ => w,
        };
        if w.contains([':', '\\', '/']) {
            return Err("Wpisz samą nazwę, bez ścieżki".into());
        }
        if w.contains(['*', '?']) {
            r.globs.push(w.into())
        } else if !w.is_empty() {
            r.words.push(w.into())
        }
    }
    Ok(r)
}

/// Zapytanie: "node_modules" (dokładna nazwa, gdy istnieje taki folder, inaczej fragment), "*.mp4", ">1GB", "<10MB", "ext:zip",
/// "dir:" / "file:"; człony łączone spacją = i. Trafienie w folder zatrzymuje szukanie w jego wnętrzu.
/// Sam rozmiar (">1GB") dotyczy plików, bo inaczej wynikiem byłyby tylko C:\Users i C:\Windows; foldery: "dir: >1GB".
pub fn search(t: &Tree, query: &str) -> Result<Vec<Id>, String> {
    if query.trim().is_empty() {
        return Ok(vec![]);
    }
    let mut q = parse(query)?;
    if !q.exts.is_empty() || (q.dir.is_none() && q.words.is_empty() && q.globs.is_empty()) {
        if q.dir == Some(true) {
            return Err("Folder nie ma rozszerzenia, usuń dir: albo ext:".into());
        }
        q.dir = Some(false);
    }
    let size = |n: &Node| n.size >= q.lo && n.size <= q.hi;
    let mut v = vec![];
    let mut exact = false;
    if let ([w], true, true) = (&q.words[..], q.globs.is_empty(), q.dir != Some(false)) {
        let seen = AtomicBool::new(false);
        v = par_walk(t, ROOT, |(b, v): &mut (String, V), i, n| {
            if !n.is_dir() || i == ROOT || lower(t.name(i), b) != w {
                return true;
            }
            seen.store(true, Relaxed);
            if size(n) {
                v.push((Reverse(n.size), i))
            }
            !size(n)
        });
        exact = seen.into_inner();
    }
    if !exact {
        v = par_walk(t, ROOT, |(b, v): &mut (String, V), i, n| {
            if i == ROOT || q.dir.is_some_and(|d| d != n.is_dir()) || !size(n) {
                return true;
            }
            let s = lower(t.name(i), b);
            if !(q.exts.is_empty() || q.exts.iter().any(|e| e == ext(s)))
                || !q.words.iter().all(|w| contains(s, w))
                || !q.globs.iter().all(|g| glob(g, s))
            {
                return true;
            }
            v.push((Reverse(n.size), i));
            false
        });
    }
    let mut v: V = v.into_par_iter().flat_map_iter(|x| x.1).collect();
    v.par_sort_unstable();
    Ok(v.into_iter().map(|x| x.1).collect())
}

/// Suma wg rozszerzenia, od największej.
pub fn types(t: &Tree, from: Id) -> Vec<TypeRow> {
    type M = HashMap<String, (u64, u64)>;
    let m = par_walk(t, from, |(b, m): &mut (String, M), i, n| {
        if !n.is_dir() && n.flags & LINK == 0 {
            let e = lower(ext(t.name(i)), b);
            if let Some(x) = m.get_mut(e) {
                x.0 += n.size;
                x.1 += 1
            } else {
                m.insert(e.into(), (n.size, 1));
            }
        }
        true
    })
    .into_par_iter()
    .map(|x| x.1)
    .reduce(M::new, |a, b| {
        let (mut a, b) = if a.len() < b.len() { (b, a) } else { (a, b) };
        for (k, v) in b {
            let x = a.entry(k).or_default();
            x.0 += v.0;
            x.1 += v.1
        }
        a
    });
    let mut v: Vec<_> = m
        .into_iter()
        .map(|(ext, (size, files))| TypeRow { cat: category(&format!("x.{ext}")), ext, size, files })
        .collect();
    v.sort_unstable_by(|a, b| b.size.cmp(&a.size).then_with(|| a.ext.cmp(&b.ext)));
    v
}

/// `n` największych plików.
pub fn largest(t: &Tree, from: Id, n: usize) -> Vec<Id> {
    if n == 0 {
        return vec![];
    }
    let cut = |v: &mut V| {
        if v.len() > n {
            v.select_nth_unstable(n - 1);
            v.truncate(n)
        }
    };
    let mut v: V = par_walk(t, from, |v: &mut V, i, x| {
        if !x.is_dir() && x.flags & LINK == 0 {
            v.push((Reverse(x.size), i));
            if v.len() >= n.saturating_mul(2).max(1024) {
                cut(v)
            }
        }
        true
    })
    .into_iter()
    .flatten()
    .collect();
    cut(&mut v);
    v.par_sort_unstable();
    v.into_iter().map(|x| x.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use px_core::{Builder, DIR};
    fn tree() -> Tree {
        let mut b = Builder::new(16);
        let w = b.push(ROOT, "Web", 0, 0, 0, DIR);
        let nm = b.push(w, "node_modules", 0, 0, 0, DIR);
        let inner = b.push(nm, "node_modules", 0, 0, 0, DIR);
        b.push(inner, "a.JS", 100, 100, 0, 0);
        b.push(w, "my-node_modules.txt", 7, 7, 0, 0);
        b.push(w, "Żółć Łąka.MP4", 3 << 30, 0, 0, 0);
        b.push(w, "klip.mp4", 5 << 20, 0, 0, 0);
        let old = b.push(ROOT, "stare", 0, 0, 0, DIR);
        b.push(old, "x.mp4", 9 << 30, 0, 0, 0);
        let l = b.push(ROOT, "Link", 0, 0, 0, DIR | LINK);
        b.push(l, "nie-wchodz.mp4", 4 << 30, 0, 0, 0);
        let mut t = b.finish("C:\\");
        t.remove(old);
        t
    }
    fn s(t: &Tree, q: &str) -> Vec<String> {
        search(t, q).unwrap().into_iter().map(|i| t.path(i)[3..].to_string()).collect()
    }
    #[test]
    fn queries() {
        let t = tree();
        let none: [&str; 0] = [];
        assert_eq!(s(&t, "NODE_modules"), ["Web\\node_modules"]);
        assert_eq!(s(&t, "file:node_modules"), ["Web\\my-node_modules.txt"]);
        assert_eq!(s(&t, "node_modules >1GB"), none);
        assert_eq!(s(&t, "node_mod"), ["Web\\node_modules", "Web\\my-node_modules.txt"]);
        assert_eq!(s(&t, "ŁĄKA"), ["Web\\Żółć Łąka.MP4"]);
        assert_eq!(s(&t, "*.mp4"), ["Web\\Żółć Łąka.MP4", "Web\\klip.mp4"]);
        assert_eq!(s(&t, "ż??ć* > 1,5 GB"), ["Web\\Żółć Łąka.MP4"]);
        assert_eq!(s(&t, "ż??ć > 1,5 GB"), none);
        assert_eq!(s(&t, "ż?ł* > 1,5 GB"), ["Web\\Żółć Łąka.MP4"]);
        assert_eq!(s(&t, "ext:.mp4,js <10MB"), ["Web\\klip.mp4", "Web\\node_modules\\node_modules\\a.JS"]);
        assert_eq!(s(&t, ">=5MB"), ["Web\\Żółć Łąka.MP4", "Web\\klip.mp4"]);
        assert_eq!(s(&t, "dir: >1GB"), ["Link", "Web"]);
        assert_eq!(s(&t, "stare"), none);
        assert_eq!(s(&t, "  "), none);
        for q in [">", ">abc", "<0", "ext:", "size:1", "dir: file:", "C:\\Web", "a/b", "dir: ext:zip", ">1.2.3GB"] {
            assert!(search(&t, q).is_err(), "{q}")
        }
    }
    #[test]
    fn globs() {
        assert!(
            glob("*", "")
                && glob("a*b*c", "axxbyyc")
                && glob("*.tar.*", "x.tar.tar.gz")
                && glob("?", "ż")
                && glob("*?ż", "aaż")
        );
        assert!(!glob("a*b", "abc") && !glob("??", "ż") && !glob("", "a"));
    }
    #[test]
    fn types_largest_category() {
        let t = tree();
        let r = types(&t, ROOT);
        assert_eq!(
            r.iter().map(|x| (x.ext.as_str(), x.files)).collect::<Vec<_>>(),
            [("mp4", 2), ("js", 1), ("txt", 1)]
        );
        assert_eq!((r[0].cat, r[0].size), (Cat::Video, (3 << 30) + (5 << 20)));
        let l: Vec<_> = largest(&t, ROOT, 2).into_iter().map(|i| t.name(i)).collect();
        assert_eq!(l, ["Żółć Łąka.MP4", "klip.mp4"]);
        assert_eq!((largest(&t, ROOT, usize::MAX).len(), largest(&t, ROOT, 0).len()), (4, 0));
        for (n, c) in [
            ("a.MP4", Cat::Video),
            ("x.ts", Cat::Code),
            ("pagefile.sys", Cat::System),
            ("a.node", Cat::App),
            ("d.vhdx", Cat::Data),
            (".zip", Cat::Other),
            ("a", Cat::Other),
            ("a.żż", Cat::Other),
            ("a.Rar", Cat::Archive),
        ] {
            assert_eq!(category(n), c, "{n}")
        }
        let all: Vec<_> = CATS.iter().flat_map(|c| c.1.split(' ')).collect();
        assert_eq!(
            all.len(),
            all.iter().collect::<std::collections::HashSet<_>>().len(),
            "rozszerzenie w dwóch kategoriach"
        );
    }
}
