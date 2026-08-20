use std::env;

use anyhow::Context;
use sqlx::{PgPool, postgres::PgPoolOptions};

#[derive(Clone)]
pub struct AppState {
    pub pool: Option<PgPool>,
}

impl AppState {
    pub async fn from_env() -> anyhow::Result<Self> {
        let Ok(database_url) = env::var("DATABASE_URL") else {
            return Ok(Self { pool: None });
        };
        if database_url.trim().is_empty() {
            return Ok(Self { pool: None });
        }

        let pool = PgPoolOptions::new()
            .max_connections(8)
            .min_connections(1)
            .acquire_timeout(std::time::Duration::from_secs(8))
            .connect(&database_url)
            .await
            .context("could not connect to Supabase Postgres")?;
        Ok(Self { pool: Some(pool) })
    }
}
