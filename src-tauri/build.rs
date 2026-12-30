fn main() {
    let manifest = tauri_build::AppManifest::new().commands(&["configure_keys", "set_layer"]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("Failed to generate desktop permissions");
}
