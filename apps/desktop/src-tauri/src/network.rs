use serde::{Deserialize, Serialize};

const MAX_CLOUD_RESPONSE_BYTES: u64 = 6 * 1024 * 1024;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudRequest {
    api_url: String,
    method: String,
    path: String,
    access_token: Option<String>,
    body: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CloudResponse {
    status: u16,
    body: String,
}

fn validate_base_url(value: &str) -> Result<String, String> {
    let value = value.trim().trim_end_matches('/');
    let parsed = reqwest::Url::parse(value)
        .map_err(|_| "L’URL de l’API Simple Free est invalide.".to_string())?;
    let local = matches!(parsed.host_str(), Some("127.0.0.1" | "localhost"));
    if parsed.scheme() != "https" && !(local && parsed.scheme() == "http") {
        return Err("L’API doit utiliser HTTPS hors développement local.".into());
    }
    if parsed.username() != "" || parsed.password().is_some() || parsed.query().is_some() {
        return Err("L’URL de l’API ne doit contenir ni identifiant ni paramètres.".into());
    }
    Ok(value.to_owned())
}

fn validate_path(value: &str) -> Result<&str, String> {
    if !value.starts_with("/api/v1/")
        || value.contains("..")
        || value.contains('#')
        || value.contains("//")
    {
        return Err("Le chemin de l’API est interdit.".into());
    }
    Ok(value)
}

#[tauri::command]
pub async fn cloud_request(request: CloudRequest) -> Result<CloudResponse, String> {
    let base_url = validate_base_url(&request.api_url)?;
    let path = validate_path(&request.path)?;
    let method = match request.method.as_str() {
        "GET" => reqwest::Method::GET,
        "POST" => reqwest::Method::POST,
        "PUT" => reqwest::Method::PUT,
        "DELETE" => reqwest::Method::DELETE,
        _ => return Err("Méthode réseau interdite.".into()),
    };
    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(8))
        .timeout(std::time::Duration::from_secs(20))
        .user_agent(format!("simple-free-desktop/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| format!("Client réseau indisponible : {error}"))?;
    let mut builder = client
        .request(method, format!("{base_url}{path}"))
        .header(reqwest::header::ACCEPT, "application/json");
    if let Some(token) = request.access_token.filter(|token| !token.is_empty()) {
        builder = builder.bearer_auth(token);
    }
    if let Some(body) = request.body {
        if serde_json::from_str::<serde_json::Value>(&body).is_err() {
            return Err("Le corps de la requête cloud n’est pas un JSON valide.".into());
        }
        builder = builder
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(body);
    }
    let mut response = builder
        .send()
        .await
        .map_err(|error| format!("L’API Simple Free est injoignable : {error}"))?;
    if response
        .content_length()
        .is_some_and(|length| length > MAX_CLOUD_RESPONSE_BYTES)
    {
        return Err("La réponse cloud dépasse la taille autorisée.".into());
    }
    let status = response.status().as_u16();
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| format!("Lecture de la réponse cloud impossible : {error}"))?
    {
        if bytes.len() as u64 + chunk.len() as u64 > MAX_CLOUD_RESPONSE_BYTES {
            return Err("La réponse cloud dépasse la taille autorisée.".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    let body = String::from_utf8(bytes)
        .map_err(|_| "La réponse cloud n’est pas du texte UTF-8.".to_string())?;
    Ok(CloudResponse { status, body })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_proxy_only_accepts_https_or_localhost() {
        assert!(validate_base_url("http://example.test").is_err());
        assert_eq!(
            validate_base_url("https://api.example.test/").unwrap(),
            "https://api.example.test"
        );
        assert!(validate_base_url("http://127.0.0.1:8787").is_ok());
    }

    #[test]
    fn cloud_proxy_rejects_paths_outside_its_api() {
        assert!(validate_path("/auth/v1/user").is_err());
        assert!(validate_path("/api/v1/../../secret").is_err());
        assert!(validate_path("/api/v1/session").is_ok());
    }
}
