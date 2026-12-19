fn main() {
    println!("cargo:rerun-if-changed=ikona.ico");
    winresource::WindowsResource::new().set_icon("ikona.ico").set("FileDescription", "pixtree").compile().expect("ikona programu");
}
