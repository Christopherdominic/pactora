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
        .route(
            "/trades",
            get(trades::list_trades).post(trades::create_trade),
        )
        .route("/trades/{id}", get(trades::get_trade))
        .route("/assistant/actions", post(assistant::run_action));

    Router::new()
        .route("/health", get(health::health))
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
        .allow_headers([header::CONTENT_TYPE])
}
