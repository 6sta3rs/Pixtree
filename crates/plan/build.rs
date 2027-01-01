//! Testy przeniesień między dyskami potrzebują folderu na drugim dysku. Bez niego `cargo test` pokazuje je jako pominięte.
fn main() {
    println!("cargo::rustc-check-cfg=cfg(far)");
    println!("cargo::rerun-if-env-changed=PIXTREE_TEST_FAR");
    if std::env::var("PIXTREE_TEST_FAR").is_ok_and(|d| !d.is_empty()) {
        println!("cargo::rustc-cfg=far")
    }
}
