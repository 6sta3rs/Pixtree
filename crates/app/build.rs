fn main() {
    println!("cargo:rerun-if-changed=icon.ico");
    // numer wersji to liczba commitów: taki sam tutaj i w wydaniu budowanym na GitHubie
    println!("cargo:rerun-if-changed=../../.git/logs/HEAD");
    println!("cargo:rerun-if-env-changed=PIXTREE_BUILD");
    let git = || {
        std::process::Command::new("git")
            .args(["rev-list", "--count", "HEAD"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    println!(
        "cargo:rustc-env=PIXTREE_BUILD={}",
        std::env::var("PIXTREE_BUILD").ok().or_else(git).unwrap_or_else(|| "0".into())
    );
    winresource::WindowsResource::new()
        .set_icon("icon.ico")
        .set("FileDescription", "pixtree")
        .compile()
        .expect("ikona programu");
}
