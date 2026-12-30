//! Gives ScreenDraw.exe its icon and version information.

fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=../assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("../assets/icon.ico")
            .set_manifest_file("app.manifest")
            .set("ProductName", "Screen Draw")
            .set("FileDescription", "Screen Draw")
            .compile()
            .expect("could not embed the icon; the Windows SDK's rc.exe is needed");
    }
}
