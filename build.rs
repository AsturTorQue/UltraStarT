// Gives the Windows .exe its icon and name (only when building with the Windows tools).
fn main() {
    println!("cargo:rerun-if-changed=assets/ultrastart.ico");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if os == "windows" && env == "msvc" {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/ultrastart.ico");
        res.set("ProductName", "UltraStarT");
        res.set("OriginalFilename", "UltraStarT.exe");
        res.set("InternalName", "UltraStarT");
        res.set("FileDescription", "UltraStarT - UltraStar karaoke song maker");
        if let Err(e) = res.compile() {
            println!("cargo:warning=no se pudo poner el icono al .exe: {e}");
        }
    }
}
