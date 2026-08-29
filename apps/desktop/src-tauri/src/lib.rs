mod network;
mod secret_store;
mod storage;
mod updates;

use tauri_plugin_dialog::DialogExt;

#[tauri::command]
async fn save_export(
    app: tauri::AppHandle,
    filename: String,
    bytes: Vec<u8>,
) -> Result<(), String> {
    let Some(path) = app
        .dialog()
        .file()
        .set_file_name(filename)
        .blocking_save_file()
    else {
        return Ok(());
    };
    let path = path
        .into_path()
        .map_err(|error| format!("Chemin de sauvegarde invalide : {error}"))?;
    std::fs::write(path, bytes).map_err(|error| format!("Échec de la sauvegarde : {error}"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            save_export,
            network::cloud_request,
            secret_store::store_refresh_token,
            secret_store::load_refresh_token,
            secret_store::clear_refresh_token,
            storage::load_app_state,
            storage::save_app_state,
            storage::export_app_backup,
            storage::import_app_backup,
            storage::list_app_snapshots,
            storage::restore_app_snapshot,
            updates::check_for_update,
            updates::install_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Simple Free");
}
