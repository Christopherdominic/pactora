use axum::{
    Router,
    http::{HeaderValue, Method, header},
    routing::{get, post},
};
use tower_http::{cors::CorsLayer, trace::TraceLayer};

use crate::config::Config;
use crate::handlers::{assistant, health, trades};
use crate::state::AppState;

pub fn build_router(state: AppState, config: &Config) -> Router {
    let api_v1 = Router::new()
        // Trades
        .route(
            "/trades",
            get(trades::list_trades).post(trades::create_trade),
        )
        .route("/trades/{id}", get(trades::get_trade))
        .route("/trades/{id}/chain", get(trades::get_chain_state))
        // Register the agreement in the escrow contract (buyer-signed).
        .route(
            "/trades/{id}/create-escrow",
            post(trades::prepare_create_escrow),
        )
        // Lifecycle transitions: each POST prepares an unsigned Soroban
        // invocation. The returned transaction is signed by the wallet and
        // submitted through `/transactions/{id}/submit`.
        .route("/trades/{id}/accept", post(trades::prepare_accept))
        .route("/trades/{id}/fund", post(trades::prepare_fund))
        .route("/trades/{id}/ship", post(trades::prepare_ship))
        .route(
            "/trades/{id}/confirm-delivery",
            post(trades::prepare_confirm_delivery),
        )
        .route("/trades/{id}/dispute", post(trades::prepare_dispute))
        .route("/trades/{id}/refund", post(trades::prepare_refund))
        .route("/trades/{id}/cancel", post(trades::prepare_cancel))
        .route("/trades/{id}/release", post(trades::prepare_release))
        // Transactions
        .route("/transactions", get(trades::list_transactions))
        .route("/transactions/{id}", get(trades::get_transaction))
        .route(
            "/transactions/{id}/submit",
            post(trades::submit_transaction),
        )
        // AI assistant
        .route("/assistant/actions", post(assistant::run_action));

    Router::new()
        .route("/health", get(health::health))
        .route(
            "/api/v1/auth/challenge",
            post(crate::handlers::auth::create_challenge),
        )
        .route("/api/v1/auth/login", post(crate::handlers::auth::login))
        .route(
            "/api/v1/auth/session",
            get(crate::handlers::auth::current_session),
        )
        .route("/api/v1/auth/logout", post(crate::handlers::auth::logout))
        .nest("/api/v1", api_v1)
        .layer(cors_layer(&config.cors_allowed_origins))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

fn cors_layer(origins: &[String]) -> CorsLayer {
    let origins: Vec<HeaderValue> = origins
        .iter()
        .filter_map(|o| match o.parse() {
            Ok(v) => Some(v),
            Err(_) => {
                tracing::warn!(origin = %o, "ignoring invalid CORS origin");
                None
            }
        })
        .collect();

    CorsLayer::new()
        .allow_origin(origins)
        .allow_methods([Method::GET, Method::POST])
        .allow_headers([header::CONTENT_TYPE, header::AUTHORIZATION])
}
