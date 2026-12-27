use super::*;

#[test]
fn protected_places() {
    let ok = |p: &str| assert_eq!(protected(p, &[]), None, "{p}");
    let no = |p: &str| assert!(protected(p, &[]).is_some(), "{p}");
    let home = std::env::var("USERPROFILE").unwrap();
    for p in [
        "C:\\",
        "c:",
        "D:\\",
        "C:/",
        "\\\\?\\C:\\",
        "",
        "x",
        "\\",
        "C:\\Windows",
        "c:/windows/",
        "C:\\WINDOWS.",
        "C:\\Windows ",
        "C:\\Windows. .\\System32",
        "\\\\?\\C:\\Windows\\System32\\x.dll",
        "\\\\.\\C:\\Windows",
        "C:\\Windows\\notepad.exe",
        "C:\\x\\..\\Windows",
        "C:\\.\\Windows",
        "C:\\\\Windows",
        "C:\\Windows::$INDEX_ALLOCATION",
        "C:\\Program Files",
        "C:\\Program Files\\App\\a.exe",
        "C:\\Program Files (x86)\\x",
        "C:\\PROGRA~1",
        "C:\\PROGRA~1\\Common Files",
        "C:\\ProgramData",
        "C:\\Users",
        "C:\\Users\\Public",
        "C:\\Users\\ktokolwiek",
        "C:\\$Recycle.Bin",
        "D:\\$RECYCLE.BIN\\S-1-5",
        "D:\\System Volume Information\\x",
        "C:\\pagefile.sys",
        "C:\\hiberfil.sys",
        "C:\\swapfile.sys",
        "\\\\localhost\\C$\\Windows",
        "\\\\127.0.0.1\\c$",
        "C:\\Documents and Settings",
        "\\\\?\\GLOBALROOT\\Device\\HarddiskVolume3\\Windows",
        "X:\\wsl\\ext4.vhdx",
    ] {
        no(p)
    }
    for p in [
        "",
        "\\",
        "\\AppData",
        "\\AppData\\Local",
        "\\appdata\\roaming\\",
        "\\AppData\\LocalLow",
        "\\AppData\\Local\\Docker\\wsl\\disk\\docker_data.vhdx",
    ] {
        no(&format!("{home}{p}"))
    }
    no(std::env::current_exe().unwrap().to_str().unwrap());
    no(std::env::current_exe().unwrap().parent().unwrap().to_str().unwrap());
    let vol = sys::volume(&vp("C:\\")).unwrap().id;
    no(&format!("{vol}Windows"));
    for p in [
        "C:\\Windows.old",
        "C:\\Programy",
        "C:\\Users\\x\\AppData\\Local\\App\\cache",
        "C:\\ProgramData\\App",
        "C:\\dane\\Windows",
        "D:\\Windowsik",
    ] {
        ok(p)
    }
    ok(&format!("{home}\\Documents\\x"));
    ok(&format!("{home}\\AppData\\Local\\SomeApp\\cache"));
    // dowiązania do miejsc chronionych
    let t = tmp();
    junction(&t.c("w"), "C:\\Windows");
    for p in ["w", "w\\System32", "W.\\notepad.exe"] {
        no(&t.c(p))
    }
    ok(&t.0); // sam folder z dowiązaniem wolno usunąć, bo nie wchodzimy do środka
              // lista użytkownika: miejsce, wnętrze i foldery nad nim, także przez dowiązanie
    fs::create_dir_all(t.c("a\\wazne\\x")).unwrap();
    junction(&t.c("j"), &t.c("a"));
    let ex = [t.c("A/wazne/")];
    for p in ["a", "a\\wazne", "a\\WAZNE\\x\\y", "j\\wazne", "j"] {
        assert!(protected(&t.c(p), &ex).is_some(), "{p}")
    }
    assert_eq!(protected(&t.c("a\\inne"), &ex), None);
    // wykonanie samo sprawdza ochronę, nawet przez dowiązanie
    put(&t.c("a\\wazne\\x\\1"), "1");
    set_protected(vec![t.c("a\\wazne")]);
    let (r, _) = go(vec![
        op(Delete, &t.c("a"), ""),
        op(Delete, &t.c("w\\notepad.exe"), ""),
        op(Move, &t.c("j\\wazne"), &t.d("w")),
    ]);
    let e = delete_forever(&[t.c("a")], "Ty");
    set_protected(vec![]);
    assert!(r.done == 0 && r.failed.len() == 3 && e.err.is_some(), "{r:?}");
    assert!(there(&t.c("a\\wazne\\x\\1")) && there("C:\\Windows\\notepad.exe"));
}
#[test]
fn wsl_folders() {
    for (dir, disk) in sys::wsl_disks() {
        assert!(protected(&dir, &[]).is_some() && protected(&disk, &[]).is_some(), "{dir}")
    }
}
