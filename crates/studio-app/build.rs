// Windows: embeds the Tobin IA icon and product name in the .exe (Explorer, taskbar, shortcuts).
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/brand/logo-tobin-ia.ico")
            .set("ProductName", "Tobin IA Vidéo Studio")
            .set("FileDescription", "Tobin IA Vidéo Studio");
        res.compile()
            .expect("Windows resource (icon) compilation failed");
    }
}
