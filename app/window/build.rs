fn main() {
    let manifest_dir = std::path::PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR not set"),
    );
    let icons_dir = manifest_dir.join("assets/icons");
    let ico_path = icons_dir.join("NemDiablo4Companion.ico");
    let png_1024_path = icons_dir.join("NemDiablo4Companion-1024.png");
    let png_256_path = icons_dir.join("NemDiablo4Companion-256.png");
    let rgba_64_path = icons_dir.join("NemDiablo4Companion-64.rgba");

    println!("cargo:rerun-if-changed={}", ico_path.display());
    println!("cargo:rerun-if-changed={}", png_1024_path.display());
    println!("cargo:rerun-if-changed={}", png_256_path.display());
    println!("cargo:rerun-if-changed={}", rgba_64_path.display());

    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon(
            ico_path
                .to_str()
                .expect("NemDiablo4Companion.ico path must be valid UTF-8"),
        );
        res.set("CompanyName", "Nemreaper");
        res.set("ProductName", "Nem Diablo 4 Companion");
        res.set("FileDescription", "Nem Diablo 4 Companion");
        res.compile()
            .expect("failed to compile Windows icon resource");
    }
}
