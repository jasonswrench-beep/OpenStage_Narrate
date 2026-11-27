fn main() {
    // Naming the commands makes each one need a permission, granted only to the main window in capabilities/.
    let commands = tauri_build::AppManifest::new().commands(&["engine_check"]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands)).expect("the program's build settings are wrong");
}
