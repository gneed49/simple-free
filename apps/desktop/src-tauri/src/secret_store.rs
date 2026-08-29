const SERVICE: &str = "com.code49.simplefree";
const REFRESH_TOKEN_ACCOUNT: &str = "supabase-refresh-token";

fn entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, REFRESH_TOKEN_ACCOUNT)
        .map_err(|error| format!("Trousseau système indisponible : {error}"))
}

#[tauri::command]
pub async fn store_refresh_token(refresh_token: String) -> Result<(), String> {
    if refresh_token.trim().is_empty() {
        return Err("Le jeton de session est vide.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        entry()?
            .set_password(&refresh_token)
            .map_err(|error| format!("Enregistrement sécurisé de la session impossible : {error}"))
    })
    .await
    .map_err(|error| format!("Tâche du trousseau interrompue : {error}"))?
}

#[tauri::command]
pub async fn load_refresh_token() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || match entry()?.get_password() {
        Ok(token) => Ok(Some(token)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(format!(
            "Lecture sécurisée de la session impossible : {error}"
        )),
    })
    .await
    .map_err(|error| format!("Tâche du trousseau interrompue : {error}"))?
}

#[tauri::command]
pub async fn clear_refresh_token() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || match entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(format!(
            "Suppression sécurisée de la session impossible : {error}"
        )),
    })
    .await
    .map_err(|error| format!("Tâche du trousseau interrompue : {error}"))?
}
