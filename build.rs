// Gives the Windows .exe its icon and file details. Does nothing on other systems.
fn main() {
    #[cfg(windows)]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("packaging/dotflow-maker.ico");
            res.set("ProductName", "Dotflow Maker");
            res.set("FileDescription", "Dotflow Maker");
            if let Err(e) = res.compile() {
                println!("cargo:warning=could not embed the Windows icon: {e}");
            }
        }
    }
    println!("cargo:rerun-if-changed=packaging/dotflow-maker.ico");
}
