use super::*;

pub(super) const G: Geometry = Geometry { cluster: 4096, record: 1024, mft_lcn: 4, mft_len: 56 << 10 };
/// Wolumin 40 klastrów; MFT w trzech kawałkach, dwa ostatnie opisane w rekordzie 15 przez listę atrybutów.
pub(super) fn image() -> Vec<u8> {
    let root = mref(5, 5);
    let file = |p: u64, n: &str, size: u64| {
        rec(
            1,
            1,
            0,
            &[
                std_info(0x20),
                fname(p, 3, n),
                nonres(0x80, "", 0, size, size.next_multiple_of(4096), None, &[0x11, 1, 1]),
            ],
        )
    };
    let dir = |seq: u16, p: u64, n: &str| rec(seq, 3, 0, &[std_info(0), fname(p, 3, n)]);
    let mut m = vec![vec![0u8; 1024]; 56];
    let list = [list_entry(0x80, 0, mref(0, 1)), list_entry(0x80, 4, mref(15, 1))].concat();
    m[0] = rec(
        1,
        1,
        0,
        &[
            std_info(6),
            res(0x20, "", &list),
            fname(root, 3, "$MFT"),
            nonres(0x80, "", 0, 56 << 10, 56 << 10, None, &[0x11, 4, 4]),
        ],
    );
    m[15] = rec(1, 1, mref(0, 1), &[nonres(0x80, "", 4, 0, 0, None, &[0x11, 8, 20, 0x11, 2, 0xF8])]);
    m[5] = dir(5, root, ".");
    m[8] = rec(8, 1, 0, &[fname(root, 3, "$BadClus"), nonres(0x80, "$Bad", 0, 1 << 39, 1 << 39, None, &[0x01, 1])]);
    m[11] = dir(11, root, "$Extend");
    m[24] = rec(
        1,
        1,
        0,
        &[fname(mref(11, 11), 3, "$UsnJrnl"), nonres(0x80, "$J", 0, 1 << 33, 1 << 33, Some(32768), &[0x01, 1])],
    );
    m[30] = dir(2, root, "Folder");
    m[31] = dir(1, mref(30, 2), "WinSxS");
    m[32] = file(mref(30, 2), "duży.bin", 10_000);
    m[33] = file(mref(30, 1), "zgubiony", 5000); // stary numer folderu
    m[34] = file(mref(33, 1), "w pliku", 100); // rodzic nie jest folderem
    m[35] = rec(
        1,
        1,
        0,
        &[
            std_info(0x20),
            fname(mref(31, 1), 1, "lib.dll"),
            fname(mref(30, 2), 1, "lib.dll"),
            nonres(0x80, "", 0, 4096, 4096, None, &[0x11, 1, 1]),
        ],
    );
    // plik rozbity: nazwa i pierwszy kawałek danych w innych rekordach
    m[36] = rec(4, 1, 0, &[std_info(0x20), res(0x20, "", &list_entry(0x30, 0, mref(50, 1)))]);
    m[50] =
        rec(1, 1, mref(36, 4), &[fname(root, 3, "rozbity"), nonres(0x80, "", 0, 70_000, 73_728, None, &[0x11, 1, 1])]);
    m[51] = rec(1, 1, mref(36, 4), &[nonres(0x80, "", 1, 0, 0, None, &[0x11, 17, 1])]);
    m[52] = rec(1, 1, mref(36, 3), &[nonres(0x80, "", 0, 9 << 30, 9 << 30, None, &[0x11, 17, 1])]); // po innym pliku
    m[40] = dir(1, mref(41, 1), "pętla1");
    m[41] = dir(1, mref(40, 1), "pętla2");
    m[42] = file(mref(40, 1), "w pętli", 1);
    m[55] = file(root, "ostatni", 8192);
    let m = m.concat();
    let mut v = vec![0xEEu8; 40 * 4096];
    for (file, lcn, n) in [(0, 4, 4), (4, 20, 8), (12, 12, 2)] {
        v[lcn * 4096..(lcn + n) * 4096].copy_from_slice(&m[file * 4096..(file + n) * 4096])
    }
    v
}
pub(super) fn run(v: &[u8], p: &Progress) -> Result<Tree, String> {
    build(
        "C:\\",
        &G,
        &|at, b| {
            b.copy_from_slice(
                at.try_into().ok().and_then(|a: usize| v.get(a..a.checked_add(b.len())?)).ok_or("odczyt")?,
            );
            Ok(())
        },
        p,
    )
}
#[test]
fn whole_volume() {
    let p = Progress::default();
    let t = run(&image(), &p).unwrap();
    let n = |s: &str| t.get(t.find(s).unwrap_or_else(|| panic!("brak {s}")));
    assert_eq!((n("C:\\Folder").size, n("C:\\Folder").files), (14_096, 3));
    assert_eq!(n("C:\\Folder\\duży.bin").alloc, 12_288);
    assert_eq!((n("C:\\Folder\\lib.dll").size, n("C:\\Folder\\WinSxS\\lib.dll").size), (4096, 0));
    assert_eq!((n("C:\\rozbity").size, n("C:\\rozbity").alloc, n("C:\\rozbity").mtime), (70_000, 73_728, unix(DAY)));
    assert_eq!(n("C:\\ostatni").size, 8192);
    assert_eq!((n("C:\\$NTFS\\$MFT").alloc, n("C:\\$NTFS\\$Extend\\$UsnJrnl").alloc), (56 << 10, 32768));
    assert_eq!(n("C:\\$NTFS").alloc, (56 << 10) + 32768);
    assert_eq!((n("C:\\$Orphans").files, n("C:\\$Orphans").size), (3, 5101));
    let (r, files) = (t.get(ROOT), t.nodes.iter().filter(|n| !n.is_dir()).count() as u32);
    assert_eq!(r.files, files); // nic nie wypadło z drzewa
    assert_eq!((p.files.load(Relaxed), p.bytes.load(Relaxed)), (files as u64, r.alloc));
    p.cancel.store(true, Relaxed);
    assert_eq!(run(&image(), &p).err().unwrap(), stopped());
}
