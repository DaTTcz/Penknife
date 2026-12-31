//! Ikona a popis souboru .exe ve Windows.

fn main() {
    println!("cargo:rerun-if-changed=../ikony/penknife.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("../ikony/penknife.ico")
            .set("ProductName", "Penknife")
            .set("FileDescription", "Penknife")
            .set("LegalCopyright", "David Trubka, PolyForm Noncommercial 1.0.0")
            .compile()
            .expect("ikona programu");
    }
}
