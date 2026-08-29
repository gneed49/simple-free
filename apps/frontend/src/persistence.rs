use gloo_storage::{LocalStorage, Storage};
use serde::Deserialize;
use simple_free_domain::AppData;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

const V2: &str = "simple-free:data:v2";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SnapshotSummary {
    pub id: i64,
    pub created_at: String,
    pub reason: String,
}

fn js_error(value: JsValue) -> String {
    value
        .as_string()
        .or_else(|| {
            js_sys::JSON::stringify(&value)
                .ok()
                .and_then(|value| value.as_string())
        })
        .unwrap_or_else(|| "La commande desktop a échoué.".into())
}

fn tauri_parts() -> Result<(JsValue, js_sys::Function), String> {
    let window = web_sys::window().ok_or_else(|| "Fenêtre indisponible.".to_string())?;
    let internals =
        js_sys::Reflect::get(&window, &"__TAURI_INTERNALS__".into()).map_err(js_error)?;
    if internals.is_undefined() || internals.is_null() {
        return Err("Fonction disponible dans l’application desktop.".into());
    }
    let invoke = js_sys::Reflect::get(&internals, &"invoke".into())
        .map_err(js_error)?
        .dyn_into::<js_sys::Function>()
        .map_err(|_| "Pont desktop indisponible.".to_string())?;
    Ok((internals, invoke))
}

pub(crate) async fn invoke(command: &str, args: &js_sys::Object) -> Result<JsValue, String> {
    let (internals, invoke) = tauri_parts()?;
    let response = invoke
        .call2(&internals, &command.into(), args)
        .map_err(js_error)?;
    JsFuture::from(js_sys::Promise::resolve(&response))
        .await
        .map_err(js_error)
}

fn payload_args(data: &AppData) -> Result<js_sys::Object, String> {
    let payload = serde_json::to_string(data)
        .map_err(|error| format!("Sérialisation des données impossible : {error}"))?;
    let args = js_sys::Object::new();
    js_sys::Reflect::set(&args, &"payload".into(), &payload.into()).map_err(js_error)?;
    Ok(args)
}

fn backup_args(data: &AppData, passphrase: &str) -> Result<js_sys::Object, String> {
    let args = payload_args(data)?;
    js_sys::Reflect::set(&args, &"passphrase".into(), &JsValue::from_str(passphrase))
        .map_err(js_error)?;
    Ok(args)
}

fn parse_data(value: JsValue) -> Result<Option<AppData>, String> {
    if value.is_null() || value.is_undefined() {
        return Ok(None);
    }
    let payload = value
        .as_string()
        .ok_or_else(|| "Réponse desktop invalide.".to_string())?;
    let mut data: AppData = serde_json::from_str(&payload)
        .map_err(|error| format!("Données desktop illisibles : {error}"))?;
    data.normalize_v2();
    Ok(Some(data))
}

pub fn is_desktop() -> bool {
    tauri_parts().is_ok()
}

pub async fn load_desktop() -> Result<Option<AppData>, String> {
    parse_data(invoke("load_app_state", &js_sys::Object::new()).await?)
}

pub async fn save(data: &AppData) -> Result<(), String> {
    if is_desktop() {
        invoke("save_app_state", &payload_args(data)?).await?;
        Ok(())
    } else {
        LocalStorage::set(V2, data)
            .map_err(|error| format!("Sauvegarde navigateur impossible : {error}"))
    }
}

pub async fn export_backup(data: &AppData, passphrase: &str) -> Result<bool, String> {
    if !is_desktop() {
        return Err(
            "L’export chiffré est disponible dans l’application desktop. Le navigateur sert uniquement au développement."
                .into(),
        );
    }
    invoke("export_app_backup", &backup_args(data, passphrase)?)
        .await?
        .as_bool()
        .ok_or_else(|| "Réponse d’export invalide.".to_string())
}

pub async fn import_backup(passphrase: &str) -> Result<Option<AppData>, String> {
    if !is_desktop() {
        return Err("La restauration guidée est disponible dans l’application desktop.".into());
    }
    let args = js_sys::Object::new();
    js_sys::Reflect::set(&args, &"passphrase".into(), &JsValue::from_str(passphrase))
        .map_err(js_error)?;
    parse_data(invoke("import_app_backup", &args).await?)
}

pub fn prompt_backup_passphrase(message: &str) -> Result<Option<String>, String> {
    let passphrase = web_sys::window()
        .ok_or_else(|| "Fenêtre indisponible.".to_string())?
        .prompt_with_message(message)
        .map_err(|_| "Saisie de la phrase secrète impossible.".to_string())?;
    match passphrase {
        Some(passphrase) if passphrase.is_empty() => Ok(Some(passphrase)),
        Some(passphrase) if passphrase.chars().count() >= 12 => Ok(Some(passphrase)),
        Some(_) => Err("La phrase secrète doit contenir au moins 12 caractères.".into()),
        None => Ok(None),
    }
}

pub async fn list_snapshots() -> Result<Vec<SnapshotSummary>, String> {
    if !is_desktop() {
        return Ok(vec![]);
    }
    let value = invoke("list_app_snapshots", &js_sys::Object::new()).await?;
    let payload = value
        .as_string()
        .ok_or_else(|| "Liste de snapshots invalide.".to_string())?;
    serde_json::from_str(&payload)
        .map_err(|error| format!("Liste de snapshots illisible : {error}"))
}

pub async fn restore_snapshot(id: i64) -> Result<AppData, String> {
    let args = js_sys::Object::new();
    js_sys::Reflect::set(&args, &"id".into(), &JsValue::from_f64(id as f64)).map_err(js_error)?;
    parse_data(invoke("restore_app_snapshot", &args).await?)?
        .ok_or_else(|| "Snapshot vide.".to_string())
}
