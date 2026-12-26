fn main() {
    #[cfg(windows)]
    {
        // Tray menus need version 6 of Windows' common controls, which a program asks for in its
        // manifest. Tauri puts that manifest only into the app itself; linked in here, test
        // programs get it too (without it they can't even start).
        let manifest = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("windows-app.manifest");
        println!("cargo:rerun-if-changed={}", manifest.display());
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());
        let windows = tauri_build::WindowsAttributes::new_without_app_manifest();
        tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows)).expect("tauri build");
    }
    #[cfg(not(windows))]
    tauri_build::build();
}
