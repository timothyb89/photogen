//! Gives the Windows program its icon and the name Windows shows for it.

fn main() {
    println!("cargo::rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/icon.ico")
            .set("ProductName", "photogen")
            .set("FileDescription", "photogen")
            .compile()
            .expect("the program's icon and name could not be compiled");
    }
}
