fn main() {
    // Naming the commands makes each one need a permission, granted only to the main window in capabilities/.
    let commands = tauri_build::AppManifest::new().commands(&[
        "engine_check",
        "get_session",
        "add_files",
        "add_folder",
        "remove_file",
        "move_file",
        "set_role",
        "mark_rest_as_sections",
        "set_mode",
        "clear_files",
        "start_check",
        "cancel_check",
        "get_report",
        "export_report",
        "play",
        "stop_playback",
        "dev_add_paths",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands)).expect("the program's build settings are wrong");
}
