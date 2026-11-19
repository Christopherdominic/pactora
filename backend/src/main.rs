//! Pactora API server entry point.
//!
//! Kept deliberately thin: everything testable lives in the library crate
//! (`src/lib.rs`) so integration tests can build the same router.

use pactora_backend::{config::Config, routes::build_router, state::AppState};
use sqlx::postgres::PgPoolOptions;
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Load `.env` from the current directory or any parent (so the repo-root
    // `.env` works when running from `backend/`). Missing file is fine.
    let _ = dotenvy::dotenv();

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("pactora_backend=info,tower_http=info")),
        )
        .init();

    let config = Config::from_env()?;

    let db = PgPoolOptions::new()
        .max_connections(config.database_max_connections)
        .acquire_timeout(std::time::Duration::from_secs(5))
        .connect(&config.database_url)
        .await
        .map_err(|e| format!("could not connect to PostgreSQL: {e}"))?;

    // Migrations are embedded at compile time and applied on startup so a
    // fresh checkout "just works". `make db-migrate` does the same via sqlx-cli.
    sqlx::migrate!("./migrations").run(&db).await?;
    tracing::info!("database migrations applied");

    let app = build_router(AppState::new(db), &config);

    let addr = config.socket_addr();
    let listener = TcpListener::bind(&addr).await?;
    tracing::info!("Pactora API listening on http://{addr}");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutdown signal received");
}
