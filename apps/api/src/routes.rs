use axum::{Json, Router, extract::State, http::StatusCode, response::IntoResponse, routing::get};
use serde::Serialize;

use crate::state::AppState;

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    service: &'static str,
    database_configured: bool,
    database_reachable: bool,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/health", get(health))
        .route("/api/v1/summary", get(summary))
}

async fn health(State(state): State<AppState>) -> Json<HealthResponse> {
    let database_reachable = match &state.pool {
        Some(pool) => sqlx::query_scalar::<_, i32>("select 1")
            .fetch_one(pool)
            .await
            .is_ok(),
        None => false,
    };
    Json(HealthResponse {
        status: "ok",
        service: "simple-free-api",
        database_configured: state.pool.is_some(),
        database_reachable,
    })
}

async fn summary(State(state): State<AppState>) -> impl IntoResponse {
    let Some(pool) = state.pool else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "database_not_configured",
                "message": "Add the Supabase DATABASE_URL to enable cloud sync."
            })),
        );
    };

    let counts = sqlx::query_as::<_, (i64, i64, i64)>(
        "select
           (select count(*) from public.clients),
           (select count(*) from public.activity_entries),
           (select count(*) from public.invoices)",
    )
    .fetch_one(&pool)
    .await;

    match counts {
        Ok((clients, activities, invoices)) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "clients": clients,
                "activities": activities,
                "invoices": invoices
            })),
        ),
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(
                serde_json::json!({"error": "database_query_failed", "message": error.to_string()}),
            ),
        ),
    }
}
