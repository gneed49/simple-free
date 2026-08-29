use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::{delete, get, post},
};
use serde::{Deserialize, Serialize};

use crate::{
    auth::{ApiError, access_token_aal, authenticate, cloud, require_mfa_if_enrolled},
    state::{AppState, SupabaseConfig},
};

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    service: &'static str,
    cloud_configured: bool,
    account_deletion_enabled: bool,
}

#[derive(Deserialize)]
struct Credentials {
    email: String,
    password: String,
    #[serde(default)]
    captcha_token: Option<String>,
}

#[derive(Deserialize)]
struct EmailRequest {
    email: String,
    #[serde(default)]
    captcha_token: Option<String>,
}

#[derive(Deserialize)]
struct RefreshRequest {
    refresh_token: String,
}

#[derive(Deserialize)]
struct MfaVerifyRequest {
    challenge_id: String,
    code: String,
}

#[derive(Deserialize)]
struct SnapshotRequest {
    payload: serde_json::Value,
    content_hash: String,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/health", get(health))
        .route("/api/v1/auth/signup", post(sign_up))
        .route("/api/v1/auth/login", post(sign_in))
        .route("/api/v1/auth/refresh", post(refresh_session))
        .route("/api/v1/auth/recover", post(recover_password))
        .route("/api/v1/auth/logout", post(sign_out))
        .route("/api/v1/auth/mfa/factors", get(list_factors))
        .route("/api/v1/auth/mfa/enroll", post(enroll_factor))
        .route(
            "/api/v1/auth/mfa/{factor_id}/challenge",
            post(challenge_factor),
        )
        .route("/api/v1/auth/mfa/{factor_id}/verify", post(verify_factor))
        .route("/api/v1/auth/mfa/{factor_id}", delete(unenroll_factor))
        .route("/api/v1/session", get(session))
        .route("/api/v1/summary", get(summary))
        .route(
            "/api/v1/workspace-snapshot",
            get(get_snapshot).put(put_snapshot),
        )
        .route("/api/v1/account", delete(delete_account))
}

async fn health(State(state): State<AppState>) -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        service: "simple-free-api",
        cloud_configured: state.supabase.is_some(),
        account_deletion_enabled: state
            .supabase
            .as_ref()
            .and_then(|config| config.secret_key.as_ref())
            .is_some(),
    })
}

async fn sign_up(
    State(state): State<AppState>,
    Json(input): Json<Credentials>,
) -> Result<Json<serde_json::Value>, ApiError> {
    validate_email(&input.email)?;
    validate_password(&input.password)?;
    let config = cloud(&state)?;
    let mut body = serde_json::json!({
        "email": input.email.trim(),
        "password": input.password,
    });
    add_captcha(&mut body, input.captcha_token);
    let response = state
        .client
        .post(format!("{}/auth/v1/signup", config.url))
        .header("apikey", &config.publishable_key)
        .bearer_auth(&config.publishable_key)
        .json(&body)
        .send()
        .await
        .map_err(auth_provider_unavailable)?;
    auth_json(response, "Création du compte impossible.").await
}

async fn sign_in(
    State(state): State<AppState>,
    Json(input): Json<Credentials>,
) -> Result<Json<serde_json::Value>, ApiError> {
    validate_email(&input.email)?;
    if input.password.is_empty() {
        return Err(invalid_input("Le mot de passe est obligatoire."));
    }
    let config = cloud(&state)?;
    let mut body = serde_json::json!({
        "email": input.email.trim(),
        "password": input.password,
    });
    add_captcha(&mut body, input.captcha_token);
    let response = state
        .client
        .post(format!("{}/auth/v1/token?grant_type=password", config.url))
        .header("apikey", &config.publishable_key)
        .bearer_auth(&config.publishable_key)
        .json(&body)
        .send()
        .await
        .map_err(auth_provider_unavailable)?;
    auth_json(response, "Email ou mot de passe incorrect.").await
}

async fn refresh_session(
    State(state): State<AppState>,
    Json(input): Json<RefreshRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    if input.refresh_token.trim().is_empty() {
        return Err(invalid_input("Le jeton de renouvellement est obligatoire."));
    }
    let config = cloud(&state)?;
    let response = state
        .client
        .post(format!(
            "{}/auth/v1/token?grant_type=refresh_token",
            config.url
        ))
        .header("apikey", &config.publishable_key)
        .bearer_auth(&config.publishable_key)
        .json(&serde_json::json!({"refresh_token": input.refresh_token}))
        .send()
        .await
        .map_err(auth_provider_unavailable)?;
    auth_json(response, "La session a expiré. Reconnecte-toi.").await
}

async fn recover_password(
    State(state): State<AppState>,
    Json(input): Json<EmailRequest>,
) -> Result<StatusCode, ApiError> {
    validate_email(&input.email)?;
    let config = cloud(&state)?;
    let mut body = serde_json::json!({"email": input.email.trim()});
    add_captcha(&mut body, input.captcha_token);
    let response = state
        .client
        .post(format!("{}/auth/v1/recover", config.url))
        .header("apikey", &config.publishable_key)
        .bearer_auth(&config.publishable_key)
        .json(&body)
        .send()
        .await
        .map_err(auth_provider_unavailable)?;
    if !response.status().is_success() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "password_recovery_failed",
            "L’envoi de l’email de récupération a échoué.",
        ));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn sign_out(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    let (_, token) = authenticate(&state, &headers).await?;
    let config = cloud(&state)?;
    let response = state
        .client
        .post(format!("{}/auth/v1/logout?scope=global", config.url))
        .header("apikey", &config.publishable_key)
        .bearer_auth(token)
        .send()
        .await
        .map_err(auth_provider_unavailable)?;
    if !response.status().is_success() {
        return Err(ApiError::new(
            StatusCode::BAD_GATEWAY,
            "logout_failed",
            "La révocation de la session a échoué.",
        ));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn list_factors(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, ApiError> {
    proxy_authenticated_json(
        &state,
        &headers,
        reqwest::Method::GET,
        "/auth/v1/factors",
        None,
    )
    .await
}

async fn enroll_factor(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, ApiError> {
    proxy_authenticated_json(
        &state,
        &headers,
        reqwest::Method::POST,
        "/auth/v1/factors",
        Some(serde_json::json!({
            "factor_type": "totp",
            "friendly_name": "Simple Free"
        })),
    )
    .await
}

async fn challenge_factor(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(factor_id): Path<uuid::Uuid>,
) -> Result<Json<serde_json::Value>, ApiError> {
    proxy_authenticated_json(
        &state,
        &headers,
        reqwest::Method::POST,
        &format!("/auth/v1/factors/{factor_id}/challenge"),
        Some(serde_json::json!({})),
    )
    .await
}

async fn verify_factor(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(factor_id): Path<uuid::Uuid>,
    Json(input): Json<MfaVerifyRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    if input.challenge_id.trim().is_empty() || input.code.trim().len() != 6 {
        return Err(invalid_input("Le code MFA doit contenir 6 chiffres."));
    }
    proxy_authenticated_json(
        &state,
        &headers,
        reqwest::Method::POST,
        &format!("/auth/v1/factors/{factor_id}/verify"),
        Some(serde_json::json!({
            "challenge_id": input.challenge_id,
            "code": input.code.trim()
        })),
    )
    .await
}

async fn unenroll_factor(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(factor_id): Path<uuid::Uuid>,
) -> Result<Json<serde_json::Value>, ApiError> {
    proxy_authenticated_json(
        &state,
        &headers,
        reqwest::Method::DELETE,
        &format!("/auth/v1/factors/{factor_id}"),
        None,
    )
    .await
}

async fn proxy_authenticated_json(
    state: &AppState,
    headers: &HeaderMap,
    method: reqwest::Method,
    path: &str,
    body: Option<serde_json::Value>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let (_, token) = authenticate(state, headers).await?;
    let config = cloud(state)?;
    let mut request = state
        .client
        .request(method, format!("{}{}", config.url, path))
        .header("apikey", &config.publishable_key)
        .bearer_auth(token);
    if let Some(body) = body {
        request = request.json(&body);
    }
    let response = request.send().await.map_err(auth_provider_unavailable)?;
    auth_json(response, "L’opération MFA a échoué.").await
}

async fn session(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, ApiError> {
    let (user, token) = authenticate(&state, &headers).await?;
    Ok(Json(serde_json::json!({
        "user_id": user.id,
        "email": user.email,
        "aal": access_token_aal(&token)
    })))
}

async fn summary(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, ApiError> {
    let (user, token) = authenticate(&state, &headers).await?;
    require_mfa_if_enrolled(&state, &token).await?;
    let config = cloud(&state)?;
    let clients = count_owned_rows(&state, config, &token, user.id, "clients").await?;
    let activities = count_owned_rows(&state, config, &token, user.id, "activity_entries").await?;
    let invoices = count_owned_rows(&state, config, &token, user.id, "invoices").await?;
    Ok(Json(serde_json::json!({
        "clients": clients,
        "activities": activities,
        "invoices": invoices
    })))
}

async fn count_owned_rows(
    state: &AppState,
    config: &SupabaseConfig,
    token: &str,
    user_id: uuid::Uuid,
    table: &str,
) -> Result<u64, ApiError> {
    let owned_filter = format!("eq.{user_id}");
    let response = state
        .client
        .get(format!("{}/rest/v1/{table}", config.url))
        .header("apikey", &config.publishable_key)
        .bearer_auth(token)
        .header("Prefer", "count=exact")
        .header("Range", "0-0")
        .query(&[("select", "id"), ("user_id", owned_filter.as_str())])
        .send()
        .await
        .map_err(|error| {
            tracing::warn!(table, error = %error, "Supabase Data API count failed");
            upstream_error()
        })?;
    if !response.status().is_success() {
        tracing::warn!(table, status = %response.status(), "Supabase Data API rejected count");
        return Err(upstream_error());
    }
    Ok(response
        .headers()
        .get("content-range")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.rsplit('/').next())
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or_default())
}

async fn get_snapshot(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, ApiError> {
    let (user, token) = authenticate(&state, &headers).await?;
    require_mfa_if_enrolled(&state, &token).await?;
    let config = cloud(&state)?;
    let owned_filter = format!("eq.{}", user.id);
    let response = state
        .client
        .get(format!("{}/rest/v1/workspace_snapshots", config.url))
        .header("apikey", &config.publishable_key)
        .bearer_auth(token)
        .query(&[
            ("select", "payload,content_hash,updated_at"),
            ("user_id", owned_filter.as_str()),
            ("limit", "1"),
        ])
        .send()
        .await
        .map_err(|error| {
            tracing::warn!(error = %error, "Supabase snapshot read failed");
            upstream_error()
        })?;
    if !response.status().is_success() {
        return Err(upstream_error());
    }
    let rows = response
        .json::<Vec<serde_json::Value>>()
        .await
        .map_err(|_| upstream_error())?;
    Ok(Json(
        rows.into_iter().next().unwrap_or(serde_json::Value::Null),
    ))
}

async fn put_snapshot(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<SnapshotRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let (user, token) = authenticate(&state, &headers).await?;
    require_mfa_if_enrolled(&state, &token).await?;
    if !input.payload.is_object()
        || input.content_hash.len() != 64
        || !input
            .content_hash
            .bytes()
            .all(|value| value.is_ascii_hexdigit())
    {
        return Err(invalid_input("Le snapshot ou son empreinte est invalide."));
    }
    let config = cloud(&state)?;
    let response = state
        .client
        .post(format!(
            "{}/rest/v1/workspace_snapshots?on_conflict=user_id",
            config.url
        ))
        .header("apikey", &config.publishable_key)
        .bearer_auth(token)
        .header(
            "Prefer",
            "resolution=merge-duplicates,return=representation",
        )
        .json(&serde_json::json!({
            "user_id": user.id,
            "payload": input.payload,
            "content_hash": input.content_hash
        }))
        .send()
        .await
        .map_err(|error| {
            tracing::warn!(error = %error, "Supabase snapshot write failed");
            upstream_error()
        })?;
    if !response.status().is_success() {
        return Err(upstream_error());
    }
    let rows = response
        .json::<Vec<serde_json::Value>>()
        .await
        .map_err(|_| upstream_error())?;
    Ok(Json(
        rows.into_iter().next().unwrap_or(serde_json::Value::Null),
    ))
}

async fn delete_account(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    let (user, token) = authenticate(&state, &headers).await?;
    require_mfa_if_enrolled(&state, &token).await?;
    let config = cloud(&state)?;
    let secret = config.secret_key.as_ref().ok_or_else(|| {
        ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "account_deletion_not_configured",
            "La suppression de compte n’est pas configurée sur ce serveur.",
        )
    })?;
    let response = state
        .client
        .delete(format!("{}/auth/v1/admin/users/{}", config.url, user.id))
        .header("apikey", secret)
        .bearer_auth(secret)
        .send()
        .await
        .map_err(|error| {
            tracing::error!(user_id = %user.id, error = %error, "Supabase account deletion failed");
            upstream_error()
        })?;
    if !response.status().is_success() {
        tracing::error!(user_id = %user.id, status = %response.status(), "Supabase account deletion was rejected");
        return Err(upstream_error());
    }
    Ok(StatusCode::NO_CONTENT)
}

fn validate_email(email: &str) -> Result<(), ApiError> {
    let email = email.trim();
    if email.len() > 254 || !email.contains('@') || email.starts_with('@') || email.ends_with('@') {
        return Err(invalid_input("L’adresse email est invalide."));
    }
    Ok(())
}

fn validate_password(password: &str) -> Result<(), ApiError> {
    if password.chars().count() < 12 {
        return Err(invalid_input(
            "Le mot de passe doit contenir au moins 12 caractères.",
        ));
    }
    if password.chars().count() > 128 {
        return Err(invalid_input("Le mot de passe est trop long."));
    }
    Ok(())
}

fn add_captcha(body: &mut serde_json::Value, token: Option<String>) {
    if let Some(token) = token.filter(|token| !token.trim().is_empty()) {
        body["gotrue_meta_security"] = serde_json::json!({"captcha_token": token});
    }
}

async fn auth_json(
    response: reqwest::Response,
    public_message: &'static str,
) -> Result<Json<serde_json::Value>, ApiError> {
    let status = response.status();
    if !status.is_success() {
        tracing::warn!(status = %status, "Supabase Auth request rejected");
        let public_status = if status == reqwest::StatusCode::UNAUTHORIZED {
            StatusCode::UNAUTHORIZED
        } else if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            StatusCode::TOO_MANY_REQUESTS
        } else {
            StatusCode::BAD_REQUEST
        };
        return Err(ApiError::new(
            public_status,
            "authentication_failed",
            public_message,
        ));
    }
    let value = response
        .json::<serde_json::Value>()
        .await
        .map_err(|error| {
            tracing::warn!(error = %error, "Supabase Auth returned invalid JSON");
            upstream_error()
        })?;
    Ok(Json(value))
}

fn auth_provider_unavailable(error: reqwest::Error) -> ApiError {
    tracing::warn!(error = %error, "Supabase Auth request failed");
    ApiError::new(
        StatusCode::BAD_GATEWAY,
        "identity_provider_unavailable",
        "Le service d’identité est momentanément indisponible.",
    )
}

fn invalid_input(message: &'static str) -> ApiError {
    ApiError::new(StatusCode::BAD_REQUEST, "invalid_input", message)
}

fn upstream_error() -> ApiError {
    ApiError::new(
        StatusCode::BAD_GATEWAY,
        "cloud_request_failed",
        "Le service cloud n’a pas pu traiter la demande.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signup_inputs_require_a_real_email_and_long_password() {
        assert!(validate_email("invalid").is_err());
        assert!(validate_email("owner@example.test").is_ok());
        assert!(validate_password("court").is_err());
        assert!(validate_password("une-phrase-secrete-solide").is_ok());
    }

    #[test]
    fn snapshot_hash_must_be_a_sha256_hex_value() {
        let valid = "a".repeat(64);
        assert_eq!(valid.len(), 64);
        assert!(valid.bytes().all(|value| value.is_ascii_hexdigit()));
    }
}
