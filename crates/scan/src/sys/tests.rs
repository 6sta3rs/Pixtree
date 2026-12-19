use super::{drives, elevate::quote, full_path, text, volume_of, wide};
use windows_sys::Win32::UI::Shell::CommandLineToArgvW;
#[test]
fn quoting_round_trip() {
    let args = ["a", "", "C:\\", "C:\\Moje pliki\\", "a\"b", "x\\\\\"y z\\\\", "żółć"];
    let line = wide(&format!("p.exe {}", args.map(quote).join(" ")));
    let mut n = 0;
    let got: Vec<String> = unsafe {
        let v = CommandLineToArgvW(line.as_ptr(), &mut n);
        (1..n as usize)
            .map(|i| {
                let p = *v.add(i);
                text(std::slice::from_raw_parts(p, (0..).position(|k| *p.add(k) == 0).unwrap()))
            })
            .collect()
    };
    assert_eq!(got, args);
}
#[test]
fn paths_and_drives() {
    assert_eq!(full_path("c:").unwrap(), "C:\\");
    assert_eq!(full_path("C:/Users/").unwrap(), "C:\\Users");
    assert_eq!(full_path("\\\\?\\C:\\Users").unwrap(), "C:\\Users");
    assert_eq!(volume_of("C:\\Windows"), "C:\\");
    let d = drives();
    let sys = d.iter().find(|d| d.root == "C:\\").unwrap();
    assert!(sys.total > sys.free && sys.free > 0 && sys.cluster >= 512 && !sys.fs.is_empty(), "{sys:?}");
}
