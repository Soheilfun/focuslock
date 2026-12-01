fn main() {
    println!("cargo:rerun-if-changed=assets/FocusLock.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/FocusLock.ico");
        res.set("ProductName", "Focus Lock");
        res.set("FileDescription", "Focus Lock — تایمر تمرکز با قفل زمان استراحت");
        res.set("CompanyName", "Focus Lock");
        res.set("LegalCopyright", "MIT License");
        if let Err(err) = res.compile() {
            println!("cargo:warning=Failed to embed Windows resources: {err}");
        }
    }
}
