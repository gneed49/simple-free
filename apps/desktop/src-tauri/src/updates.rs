use tauri_plugin_updater::UpdaterExt;

#[tauri::command]
pub async fn check_for_update(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let update = app
        .updater()
        .map_err(public_error)?
        .check()
        .await
        .map_err(public_error)?;
    Ok(update.map(|update| update.version))
}

#[tauri::command]
pub async fn install_update(app: tauri::AppHandle) -> Result<(), String> {
    let Some(update) = app
        .updater()
        .map_err(public_error)?
        .check()
        .await
        .map_err(public_error)?
    else {
        return Err("Aucune mise à jour n’est disponible.".into());
    };
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(public_error)?;
    app.restart();
}

fn public_error(error: impl std::fmt::Display) -> String {
    tracing::warn!(%error, "updater operation failed");
    "Le service de mise à jour signé est momentanément indisponible.".into()
}
