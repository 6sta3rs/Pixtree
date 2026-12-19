use super::*;

#[test]
fn single_records() {
    let root = mref(5, 5);
    // zawartość wychodzi poza pierwszy sektor, więc bez przywrócenia końcówek nazwa byłaby zepsuta
    let long = "ż".repeat(250);
    let mut r =
        rec(3, 1, 0, &[std_info(0x20), fname(root, 1, &long), fname(root, 2, "KROTKA~1"), res(0x80, "", &[7; 33])]);
    let x = parse(&mut r).unwrap();
    assert_eq!((x.size, x.alloc, x.seq, x.dir, x.mtime), (33, 0, 3, false, unix(DAY)));
    assert_eq!(x.names, [(root, false, long), (root, true, "KROTKA~1".into())]);
    // dziurawy plik: liczy się pole "total allocated"; strumień nazwany dokłada miejsce, nie rozmiar
    let mut r = rec(
        1,
        1,
        0,
        &[
            fname(root, 3, "a"),
            nonres(0x80, "", 0, 1 << 30, 1 << 30, Some(8192), &[0x01, 5]),
            nonres(0x80, "WofCompressedData", 0, 5000, 8192, None, &[0x11, 2, 9]),
        ],
    );
    let x = parse(&mut r).unwrap();
    assert_eq!((x.size, x.alloc), (1 << 30, 16384));
    // junction
    let mut r = rec(1, 3, 0, &[std_info(0x400), fname(root, 3, "j"), res(0xC0, "", &0xA000_0003u32.to_le_bytes())]);
    let x = parse(&mut r).unwrap();
    assert_eq!(flags(x.dir, x.attr, x.tag), DIR | px_core::LINK);
    assert_eq!(flags(false, 0x400 | 0x1000, 0x9000_601A), px_core::CLOUD);
    assert_eq!(flags(true, 0x10 | 0x400, 0x9000_601A), DIR);
    // usunięty, rozdarty zapis, zły podpis, ucięty
    let ok = rec(1, 1, 0, &[fname(root, 3, "a")]);
    assert!(parse(&mut rec(1, 0, 0, &[fname(root, 3, "a")])).is_none());
    for (i, v) in [(1022, 0), (0, b'B'), (6, 9)] {
        let mut r = ok.clone();
        r[i] = v;
        assert!(parse(&mut r).is_none())
    }
    for n in 0..1024 {
        assert!(parse(&mut ok[..n].to_vec()).is_none())
    }
}
#[test]
fn empty_parts_are_skipped() {
    let mb = 1 << 20;
    let mut bits = vec![0u8; 16 << 10]; // 128 tys. rekordów po 1 KB = 128 MB tabeli
    bits[0] = 1;
    bits[10 << 10] = 8; // rekord w 80. megabajcie
    assert_eq!(jobs(&bits, 1024, 4096, 128 * mb), [(0, 64 << 10), (80 * mb, 64 << 10)]);
    let all = |v: Vec<(u64, u64)>| {
        v.iter().fold(0, |at, j| {
            assert!(j.0 == at && j.1 <= CHUNK as u64);
            at + j.1
        })
    };
    assert_eq!(all(jobs(&[], 1024, 4096, 9 * mb + 4096)), 9 * mb + 4096);
    assert_eq!(all(jobs(&bits[..0], 4096, 65536, 9 * mb)), 9 * mb);
    assert_eq!(all(jobs(&[255; 8 << 10], 1024, 4096, 70 * mb)), 70 * mb); // końcówki bez bitmapy nie wolno zgubić
}
#[test]
fn data_runs() {
    let r = |b: &[u8]| runs(&nonres(0x80, "", 0, 0, 0, None, b));
    assert_eq!(
        r(&[0x21, 0x18, 0x34, 0x56, 0x11, 4, 0xF0, 0x01, 9]),
        Some(vec![(0x18, Some(0x5634)), (4, Some(0x5624)), (9, None)])
    );
    assert_eq!(r(&[0x11, 4, 0xF0]), None); // ujemny klaster
    assert_eq!(r(&[0xF1, 1]), None);
    assert_eq!(r(&[0x10, 1]), None);
}
