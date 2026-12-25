fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon/dexide.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/icon/dexide.ico");
        res.set("ProductName", "Dexide");
        res.set("FileDescription", "Dexide, a six-operator FM synthesizer");
        res.compile().expect("the Windows icon could not be added");
    }
}
