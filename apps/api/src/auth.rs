use axum::{
    Json,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};

use crate::state::{AppState, SupabaseConfig};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthenticatedUser {
    pub id: uuid::Uuid,
    pub email: Option<String>,
}

#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    code: &'static str,
    message: &'static str,
}

impl ApiError {
    pub fn new(status: StatusCode, code: &'static str, message: &'static str) -> Self {
        Self {
            status,
            code,
            message,
        }
    }

    pub fn cloud_unavailable() -> Self {
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "cloud_not_configured",
            "Le service cloud n’est pas configuré.",
        )
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(serde_json::json!({
                "error": self.code,
                "message": self.message
            })),
        )
            .into_response()
    }
}

pub fn cloud(state: &AppState) -> Result<&SupabaseConfig, ApiError> {
    state
        .supabase
        .as_ref()
        .ok_or_else(ApiError::cloud_unavailable)
}

pub fn bearer_token(headers: &HeaderMap) -> Result<&str, ApiError> {
    let value = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::UNAUTHORIZED,
                "authentication_required",
                "Authentification requise.",
            )
        })?;
    value
        .strip_prefix("Bearer ")
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::UNAUTHORIZED,
                "invalid_authorization",
                "Jeton d’authentification invalide.",
            )
        })
}

pub async fn authenticate(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<(AuthenticatedUser, String), ApiError> {
    let config = cloud(state)?;
    let token = bearer_token(headers)?.to_owned();
    let response = state
        .client
        .get(format!("{}/auth/v1/user", config.url))
        .header("apikey", &config.publishable_key)
        .bearer_auth(&token)
        .send()
        .await
        .map_err(|error| {
            tracing::warn!(error = %error, "Supabase Auth user validation failed");
            ApiError::new(
                StatusCode::BAD_GATEWAY,
                "identity_provider_unavailable",
                "Le service d’identité est momentanément indisponible.",
            )
        })?;
    if response.status() != reqwest::StatusCode::OK {
        return Err(ApiError::new(
            StatusCode::UNAUTHORIZED,
            "invalid_session",
            "La session est invalide ou expirée.",
        ));
    }
    let user = response
        .json::<AuthenticatedUser>()
        .await
        .map_err(|error| {
            tracing::warn!(error = %error, "Supabase Auth returned an invalid user payload");
            ApiError::new(
                StatusCode::BAD_GATEWAY,
                "identity_response_invalid",
                "La réponse du service d’identité est invalide.",
            )
        })?;
    Ok((user, token))
}

pub fn access_token_aal(token: &str) -> Option<&str> {
    let payload = token.split('.').nth(1)?;
    let payload = URL_SAFE_NO_PAD.decode(payload).ok()?;
    let claims = serde_json::from_slice::<serde_json::Value>(&payload).ok()?;
    match claims.get("aal")?.as_str()? {
        "aal1" => Some("aal1"),
        "aal2" => Some("aal2"),
        _ => None,
    }
}

pub async fn require_mfa_if_enrolled(state: &AppState, token: &str) -> Result<(), ApiError> {
    let config = cloud(state)?;
    let response = state
        .client
        .get(format!("{}/auth/v1/factors", config.url))
        .header("apikey", &config.publishable_key)
        .bearer_auth(token)
        .send()
        .await
        .map_err(|error| {
            tracing::warn!(error = %error, "Supabase factor check failed");
            ApiError::new(
                StatusCode::BAD_GATEWAY,
                "identity_provider_unavailable",
                "Le service d’identité est momentanément indisponible.",
            )
        })?;
    if !response.status().is_success() {
        return Err(ApiError::new(
            StatusCode::BAD_GATEWAY,
            "factor_check_failed",
            "La sécurité du compte n’a pas pu être vérifiée.",
        ));
    }
    let factors = response
        .json::<serde_json::Value>()
        .await
        .map_err(|error| {
            tracing::warn!(error = %error, "Supabase returned invalid factors");
            ApiError::new(
                StatusCode::BAD_GATEWAY,
                "factor_response_invalid",
                "La sécurité du compte n’a pas pu être vérifiée.",
            )
        })?;
    let verified_factor = ["totp", "phone"]
        .into_iter()
        .filter_map(|kind| factors.get(kind).and_then(serde_json::Value::as_array))
        .flatten()
        .any(|factor| factor.get("status").and_then(serde_json::Value::as_str) == Some("verified"));
    if verified_factor && access_token_aal(token) != Some("aal2") {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "mfa_required",
            "Confirme le code de double authentification avant cette opération.",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bearer_parser_rejects_non_bearer_values() {
        let mut headers = HeaderMap::new();
        headers.insert(
            axum::http::header::AUTHORIZATION,
            "Basic abc".parse().unwrap(),
        );
        assert!(bearer_token(&headers).is_err());
        headers.insert(
            axum::http::header::AUTHORIZATION,
            "Bearer access-token".parse().unwrap(),
        );
        assert_eq!(bearer_token(&headers).unwrap(), "access-token");
    }

    #[test]
    fn reads_the_assurance_level_from_a_validated_jwt() {
        let payload = URL_SAFE_NO_PAD.encode(br#"{"aal":"aal2"}"#);
        let token = format!("header.{payload}.signature");
        assert_eq!(access_token_aal(&token), Some("aal2"));
        assert_eq!(access_token_aal("not-a-jwt"), None);
    }
}
