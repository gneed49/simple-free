use gloo_net::http::Request;
use gloo_storage::{LocalStorage, SessionStorage, Storage};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use simple_free_domain::{AppData, SyncDecision, plan_sync};
use wasm_bindgen::JsValue;

use crate::persistence;

const CONFIG_KEY: &str = "simple-free:cloud-config:v1";
const BROWSER_REFRESH_TOKEN_KEY: &str = "simple-free:refresh-token:session";
const BASE_HASH_KEY: &str = "simple-free:cloud-base-hash:v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CloudConfig {
    pub api_url: String,
}

impl CloudConfig {
    pub fn normalized(&self) -> Result<Self, String> {
        let api_url = self.api_url.trim().trim_end_matches('/').to_string();
        let secure = api_url.starts_with("https://");
        let local =
            api_url.starts_with("http://127.0.0.1:") || api_url.starts_with("http://localhost:");
        if !secure && !local {
            return Err("L’URL doit utiliser HTTPS hors développement local.".into());
        }
        if api_url.contains('@') || api_url.contains('?') || api_url.contains('#') {
            return Err("L’URL de l’API ne doit contenir ni identifiant ni paramètre.".into());
        }
        Ok(Self { api_url })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudUser {
    pub id: String,
    pub email: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthSession {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: u64,
    pub token_type: String,
    pub user: CloudUser,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignupOutcome {
    SignedIn(AuthSession),
    ConfirmationRequired,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MfaFactor {
    pub id: String,
    #[serde(default)]
    pub friendly_name: Option<String>,
    pub status: String,
    #[serde(rename = "factor_type", default)]
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TotpEnrollment {
    pub id: String,
    pub totp: TotpDetails,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TotpDetails {
    #[serde(default)]
    pub qr_code: String,
    #[serde(default)]
    pub secret: String,
    #[serde(default)]
    pub uri: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MfaChallenge {
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CloudSnapshot {
    pub payload: AppData,
    pub content_hash: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SyncOutcome {
    NoChange,
    Uploaded,
    Downloaded(AppData),
    Conflict(CloudSnapshot),
}

#[derive(Debug)]
struct ApiResponse {
    status: u16,
    body: String,
}

pub fn load_config() -> CloudConfig {
    LocalStorage::get(CONFIG_KEY).unwrap_or_default()
}

pub fn save_config(config: &CloudConfig) -> Result<CloudConfig, String> {
    let config = config.normalized()?;
    LocalStorage::set(CONFIG_KEY, &config).map_err(|error| {
        format!("Enregistrement de la configuration cloud impossible : {error}")
    })?;
    Ok(config)
}

pub async fn sign_up(
    config: &CloudConfig,
    email: &str,
    password: &str,
) -> Result<SignupOutcome, String> {
    let response = api_request(
        config,
        "POST",
        "/api/v1/auth/signup",
        None,
        Some(serde_json::json!({"email": email, "password": password})),
    )
    .await?;
    let value: serde_json::Value = parse_json(response)?;
    if value.get("access_token").is_some() {
        Ok(SignupOutcome::SignedIn(session_from_value(value)?))
    } else {
        Ok(SignupOutcome::ConfirmationRequired)
    }
}

pub async fn sign_in(
    config: &CloudConfig,
    email: &str,
    password: &str,
) -> Result<AuthSession, String> {
    let response = api_request(
        config,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(serde_json::json!({"email": email, "password": password})),
    )
    .await?;
    session_from_value(parse_json(response)?)
}

pub async fn refresh_session(
    config: &CloudConfig,
    refresh_token: &str,
) -> Result<AuthSession, String> {
    let response = api_request(
        config,
        "POST",
        "/api/v1/auth/refresh",
        None,
        Some(serde_json::json!({"refresh_token": refresh_token})),
    )
    .await?;
    session_from_value(parse_json(response)?)
}

pub async fn recover_password(config: &CloudConfig, email: &str) -> Result<(), String> {
    api_request(
        config,
        "POST",
        "/api/v1/auth/recover",
        None,
        Some(serde_json::json!({"email": email})),
    )
    .await?;
    Ok(())
}

pub async fn sign_out(config: &CloudConfig, access_token: &str) -> Result<(), String> {
    api_request(
        config,
        "POST",
        "/api/v1/auth/logout",
        Some(access_token),
        None,
    )
    .await?;
    clear_refresh_token().await
}

pub async fn delete_account(config: &CloudConfig, access_token: &str) -> Result<(), String> {
    api_request(
        config,
        "DELETE",
        "/api/v1/account",
        Some(access_token),
        None,
    )
    .await?;
    clear_refresh_token().await
}

pub async fn list_factors(
    config: &CloudConfig,
    access_token: &str,
) -> Result<Vec<MfaFactor>, String> {
    let response = api_request(
        config,
        "GET",
        "/api/v1/auth/mfa/factors",
        Some(access_token),
        None,
    )
    .await?;
    let value: serde_json::Value = parse_json(response)?;
    let mut factors = Vec::new();
    for key in ["totp", "phone"] {
        if let Some(items) = value.get(key).and_then(serde_json::Value::as_array) {
            for item in items {
                factors.push(
                    serde_json::from_value(item.clone())
                        .map_err(|error| format!("Facteur MFA invalide : {error}"))?,
                );
            }
        }
    }
    Ok(factors)
}

pub async fn enroll_totp(
    config: &CloudConfig,
    access_token: &str,
) -> Result<TotpEnrollment, String> {
    let response = api_request(
        config,
        "POST",
        "/api/v1/auth/mfa/enroll",
        Some(access_token),
        None,
    )
    .await?;
    parse_json(response)
}

pub async fn challenge_factor(
    config: &CloudConfig,
    access_token: &str,
    factor_id: &str,
) -> Result<MfaChallenge, String> {
    validate_uuid(factor_id)?;
    let response = api_request(
        config,
        "POST",
        &format!("/api/v1/auth/mfa/{factor_id}/challenge"),
        Some(access_token),
        None,
    )
    .await?;
    parse_json(response)
}

pub async fn verify_factor(
    config: &CloudConfig,
    access_token: &str,
    factor_id: &str,
    challenge_id: &str,
    code: &str,
) -> Result<AuthSession, String> {
    validate_uuid(factor_id)?;
    let response = api_request(
        config,
        "POST",
        &format!("/api/v1/auth/mfa/{factor_id}/verify"),
        Some(access_token),
        Some(serde_json::json!({
            "challenge_id": challenge_id,
            "code": code
        })),
    )
    .await?;
    session_from_value(parse_json(response)?)
}

pub async fn unenroll_factor(
    config: &CloudConfig,
    access_token: &str,
    factor_id: &str,
) -> Result<(), String> {
    validate_uuid(factor_id)?;
    api_request(
        config,
        "DELETE",
        &format!("/api/v1/auth/mfa/{factor_id}"),
        Some(access_token),
        None,
    )
    .await?;
    Ok(())
}

pub async fn save_refresh_token(token: &str) -> Result<(), String> {
    if persistence::is_desktop() {
        let request = js_sys::Object::new();
        js_sys::Reflect::set(&request, &"refreshToken".into(), &JsValue::from_str(token))
            .map_err(|_| "Préparation du trousseau impossible.".to_string())?;
        persistence::invoke("store_refresh_token", &request).await?;
        Ok(())
    } else {
        SessionStorage::set(BROWSER_REFRESH_TOKEN_KEY, token)
            .map_err(|error| format!("Session navigateur impossible : {error}"))
    }
}

pub async fn load_refresh_token() -> Result<Option<String>, String> {
    if persistence::is_desktop() {
        let value = persistence::invoke("load_refresh_token", &js_sys::Object::new()).await?;
        if value.is_null() || value.is_undefined() {
            Ok(None)
        } else {
            value
                .as_string()
                .map(Some)
                .ok_or_else(|| "Jeton du trousseau invalide.".to_string())
        }
    } else {
        Ok(SessionStorage::get(BROWSER_REFRESH_TOKEN_KEY).ok())
    }
}

pub async fn clear_refresh_token() -> Result<(), String> {
    if persistence::is_desktop() {
        persistence::invoke("clear_refresh_token", &js_sys::Object::new()).await?;
    } else {
        SessionStorage::delete(BROWSER_REFRESH_TOKEN_KEY);
    }
    Ok(())
}

pub async fn synchronize(
    config: &CloudConfig,
    session: &AuthSession,
    local: &AppData,
) -> Result<SyncOutcome, String> {
    let local_hash = hash_data(local)?;
    let remote = get_snapshot(config, &session.access_token).await?;
    let Some(remote) = remote else {
        put_snapshot(config, &session.access_token, local, &local_hash).await?;
        save_base_hash(&local_hash)?;
        return Ok(SyncOutcome::Uploaded);
    };
    let base_hash = load_base_hash();
    match plan_sync(
        Some(&local_hash),
        Some(&remote.content_hash),
        base_hash.as_deref(),
    ) {
        SyncDecision::NoChange => {
            save_base_hash(&local_hash)?;
            Ok(SyncOutcome::NoChange)
        }
        SyncDecision::UploadLocal => {
            put_snapshot(config, &session.access_token, local, &local_hash).await?;
            save_base_hash(&local_hash)?;
            Ok(SyncOutcome::Uploaded)
        }
        SyncDecision::DownloadRemote => {
            save_base_hash(&remote.content_hash)?;
            Ok(SyncOutcome::Downloaded(remote.payload))
        }
        SyncDecision::Conflict => Ok(SyncOutcome::Conflict(remote)),
    }
}

pub async fn force_upload(
    config: &CloudConfig,
    session: &AuthSession,
    local: &AppData,
) -> Result<(), String> {
    let hash = hash_data(local)?;
    put_snapshot(config, &session.access_token, local, &hash).await?;
    save_base_hash(&hash)
}

pub fn accept_remote(remote: &CloudSnapshot) -> Result<AppData, String> {
    save_base_hash(&remote.content_hash)?;
    Ok(remote.payload.clone())
}

async fn get_snapshot(
    config: &CloudConfig,
    access_token: &str,
) -> Result<Option<CloudSnapshot>, String> {
    let response = api_request(
        config,
        "GET",
        "/api/v1/workspace-snapshot",
        Some(access_token),
        None,
    )
    .await?;
    if response.body.trim().is_empty() || response.body.trim() == "null" {
        return Ok(None);
    }
    parse_json(response).map(Some)
}

async fn put_snapshot(
    config: &CloudConfig,
    access_token: &str,
    data: &AppData,
    content_hash: &str,
) -> Result<(), String> {
    api_request(
        config,
        "PUT",
        "/api/v1/workspace-snapshot",
        Some(access_token),
        Some(serde_json::json!({
            "payload": data,
            "content_hash": content_hash
        })),
    )
    .await?;
    Ok(())
}

fn hash_data(data: &AppData) -> Result<String, String> {
    let bytes = serde_json::to_vec(data)
        .map_err(|error| format!("Empreinte locale impossible : {error}"))?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}

fn save_base_hash(hash: &str) -> Result<(), String> {
    LocalStorage::set(BASE_HASH_KEY, hash)
        .map_err(|error| format!("État de synchronisation impossible : {error}"))
}

fn load_base_hash() -> Option<String> {
    LocalStorage::get(BASE_HASH_KEY).ok()
}

fn session_from_value(value: serde_json::Value) -> Result<AuthSession, String> {
    let session: AuthSession = serde_json::from_value(value)
        .map_err(|error| format!("Session cloud invalide : {error}"))?;
    if session.access_token.is_empty() || session.refresh_token.is_empty() {
        return Err("La session cloud ne contient pas les jetons attendus.".into());
    }
    Ok(session)
}

fn validate_uuid(value: &str) -> Result<(), String> {
    uuid::Uuid::parse_str(value)
        .map(|_| ())
        .map_err(|_| "Identifiant MFA invalide.".to_string())
}

fn parse_json<T: DeserializeOwned>(response: ApiResponse) -> Result<T, String> {
    serde_json::from_str(&response.body)
        .map_err(|error| format!("Réponse de l’API illisible : {error}"))
}

async fn api_request(
    config: &CloudConfig,
    method: &str,
    path: &str,
    access_token: Option<&str>,
    body: Option<serde_json::Value>,
) -> Result<ApiResponse, String> {
    let config = config.normalized()?;
    let body = body
        .map(|body| serde_json::to_string(&body))
        .transpose()
        .map_err(|error| format!("Requête cloud invalide : {error}"))?;
    let response = if persistence::is_desktop() {
        desktop_request(&config, method, path, access_token, body.as_deref()).await?
    } else {
        browser_request(&config, method, path, access_token, body.as_deref()).await?
    };
    if !(200..300).contains(&response.status) {
        return Err(public_api_error(&response.body, response.status));
    }
    Ok(response)
}

async fn desktop_request(
    config: &CloudConfig,
    method: &str,
    path: &str,
    access_token: Option<&str>,
    body: Option<&str>,
) -> Result<ApiResponse, String> {
    let request = js_sys::Object::new();
    for (key, value) in [
        ("apiUrl", Some(config.api_url.as_str())),
        ("method", Some(method)),
        ("path", Some(path)),
        ("accessToken", access_token),
        ("body", body),
    ] {
        js_sys::Reflect::set(
            &request,
            &JsValue::from_str(key),
            &value.map(JsValue::from_str).unwrap_or(JsValue::NULL),
        )
        .map_err(|_| "Préparation de la requête desktop impossible.".to_string())?;
    }
    let args = js_sys::Object::new();
    js_sys::Reflect::set(&args, &"request".into(), &request)
        .map_err(|_| "Préparation de la requête desktop impossible.".to_string())?;
    let value = persistence::invoke("cloud_request", &args).await?;
    let status = js_sys::Reflect::get(&value, &"status".into())
        .ok()
        .and_then(|value| value.as_f64())
        .ok_or_else(|| "Statut cloud desktop invalide.".to_string())? as u16;
    let body = js_sys::Reflect::get(&value, &"body".into())
        .ok()
        .and_then(|value| value.as_string())
        .ok_or_else(|| "Réponse cloud desktop invalide.".to_string())?;
    Ok(ApiResponse { status, body })
}

async fn browser_request(
    config: &CloudConfig,
    method: &str,
    path: &str,
    access_token: Option<&str>,
    body: Option<&str>,
) -> Result<ApiResponse, String> {
    let url = format!("{}{}", config.api_url, path);
    let mut builder = match method {
        "GET" => Request::get(&url),
        "POST" => Request::post(&url),
        "PUT" => Request::put(&url),
        "DELETE" => Request::delete(&url),
        _ => return Err("Méthode cloud interdite.".into()),
    }
    .header("Accept", "application/json");
    if let Some(token) = access_token {
        builder = builder.header("Authorization", &format!("Bearer {token}"));
    }
    let response = if let Some(body) = body {
        builder
            .header("Content-Type", "application/json")
            .body(body)
            .map_err(|error| format!("Requête cloud impossible : {error}"))?
            .send()
            .await
    } else {
        builder.send().await
    }
    .map_err(|error| format!("L’API Simple Free est injoignable : {error}"))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|error| format!("Lecture de la réponse cloud impossible : {error}"))?;
    Ok(ApiResponse { status, body })
}

fn public_api_error(body: &str, status: u16) -> String {
    #[derive(Deserialize)]
    struct ErrorBody {
        message: Option<String>,
    }
    serde_json::from_str::<ErrorBody>(body)
        .ok()
        .and_then(|value| value.message)
        .filter(|message| !message.trim().is_empty())
        .unwrap_or_else(|| format!("L’API Simple Free a refusé la demande ({status})."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_configuration_requires_https_outside_localhost() {
        assert!(
            CloudConfig {
                api_url: "http://api.example.test".into()
            }
            .normalized()
            .is_err()
        );
        assert!(
            CloudConfig {
                api_url: "https://api.example.test/".into()
            }
            .normalized()
            .is_ok()
        );
    }

    #[test]
    fn stable_hash_changes_with_business_data() {
        let first = AppData::empty();
        let mut second = first.clone();
        second.profile.owner_name = "Geoffrey".into();
        assert_ne!(hash_data(&first).unwrap(), hash_data(&second).unwrap());
    }
}
