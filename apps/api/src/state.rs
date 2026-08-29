use std::{
    collections::HashMap,
    env,
    net::IpAddr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use anyhow::{Context, bail};

#[derive(Clone, Debug)]
pub struct SupabaseConfig {
    pub url: String,
    pub publishable_key: String,
    pub secret_key: Option<String>,
}

impl SupabaseConfig {
    fn from_env() -> anyhow::Result<Option<Self>> {
        let url = env::var("SUPABASE_URL").unwrap_or_default();
        let publishable_key = env::var("SUPABASE_PUBLISHABLE_KEY").unwrap_or_default();
        if url.trim().is_empty() && publishable_key.trim().is_empty() {
            return Ok(None);
        }
        if url.trim().is_empty() || publishable_key.trim().is_empty() {
            bail!("SUPABASE_URL and SUPABASE_PUBLISHABLE_KEY must be configured together");
        }
        if publishable_key.trim().starts_with("sb_secret_") {
            bail!("SUPABASE_PUBLISHABLE_KEY must never contain a secret key");
        }
        let url = normalize_supabase_url(&url)?;
        let secret_key = env::var("SUPABASE_SECRET_KEY")
            .ok()
            .filter(|value| !value.trim().is_empty());
        Ok(Some(Self {
            url,
            publishable_key: publishable_key.trim().to_owned(),
            secret_key,
        }))
    }
}

fn normalize_supabase_url(value: &str) -> anyhow::Result<String> {
    let value = value.trim().trim_end_matches('/');
    let parsed = reqwest::Url::parse(value).context("SUPABASE_URL must be a valid URL")?;
    let local = matches!(parsed.host_str(), Some("127.0.0.1" | "localhost"));
    if parsed.scheme() != "https" && !(local && parsed.scheme() == "http") {
        bail!("SUPABASE_URL must use HTTPS outside local development");
    }
    if parsed.username() != "" || parsed.password().is_some() {
        bail!("SUPABASE_URL must not contain credentials");
    }
    Ok(value.to_owned())
}

#[derive(Clone)]
pub struct RequestLimiter {
    max_per_minute: usize,
    entries: Arc<Mutex<HashMap<IpAddr, Window>>>,
}

#[derive(Clone, Copy)]
struct Window {
    started_at: Instant,
    requests: usize,
}

impl RequestLimiter {
    fn new(max_per_minute: usize) -> Self {
        Self {
            max_per_minute,
            entries: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn allow(&self, ip: IpAddr) -> bool {
        let now = Instant::now();
        let mut entries = self.entries.lock().expect("request limiter poisoned");
        entries
            .retain(|_, window| now.duration_since(window.started_at) < Duration::from_secs(120));
        let window = entries.entry(ip).or_insert(Window {
            started_at: now,
            requests: 0,
        });
        if now.duration_since(window.started_at) >= Duration::from_secs(60) {
            *window = Window {
                started_at: now,
                requests: 0,
            };
        }
        if window.requests >= self.max_per_minute {
            return false;
        }
        window.requests += 1;
        true
    }
}

#[derive(Clone)]
pub struct AppState {
    pub client: reqwest::Client,
    pub supabase: Option<SupabaseConfig>,
    pub allowed_origins: Vec<String>,
    pub limiter: RequestLimiter,
}

impl AppState {
    pub fn from_env() -> anyhow::Result<Self> {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(15))
            .user_agent(format!("simple-free-api/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .context("could not create the HTTP client")?;
        let allowed_origins = env::var("ALLOWED_ORIGINS")
            .unwrap_or_else(|_| {
                "http://127.0.0.1:1420,tauri://localhost,http://tauri.localhost".into()
            })
            .split(',')
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned)
            .collect::<Vec<_>>();
        let max_per_minute = env::var("RATE_LIMIT_PER_MINUTE")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(60);
        Ok(Self {
            client,
            supabase: SupabaseConfig::from_env()?,
            allowed_origins,
            limiter: RequestLimiter::new(max_per_minute),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_supabase_urls_require_https() {
        assert!(normalize_supabase_url("http://project.supabase.test").is_err());
        assert_eq!(
            normalize_supabase_url("https://project.supabase.test/").unwrap(),
            "https://project.supabase.test"
        );
        assert!(normalize_supabase_url("http://127.0.0.1:54321").is_ok());
    }

    #[test]
    fn limiter_rejects_requests_after_the_configured_budget() {
        let limiter = RequestLimiter::new(2);
        let ip = "127.0.0.1".parse().unwrap();
        assert!(limiter.allow(ip));
        assert!(limiter.allow(ip));
        assert!(!limiter.allow(ip));
    }
}
