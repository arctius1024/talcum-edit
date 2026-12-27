fn main() {
    let mut attributes = tauri_build::Attributes::new();
    let target = |name: &str| std::env::var(name).unwrap_or_default();
    if target("CARGO_CFG_TARGET_OS") == "windows" && target("CARGO_CFG_TARGET_ENV") == "msvc" {
        // Tauri adds its manifest to the app only, but the tests don't start without it
        // either: it selects the version of the system's dialogs that Talcum is linked to.
        attributes = attributes
            .windows_attributes(tauri_build::WindowsAttributes::new_without_app_manifest());
        let manifest = std::path::Path::new(&target("CARGO_MANIFEST_DIR"))
            .join("windows")
            .join("app-manifest.xml");
        println!("cargo:rerun-if-changed={}", manifest.display());
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());
    }
    tauri_build::try_build(attributes).expect("could not run Tauri's build script");
}
