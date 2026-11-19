//! HTTP-level integration tests against a real PostgreSQL database.
//!
//! `#[sqlx::test]` creates a fresh, isolated database per test (using the
//! server in `DATABASE_URL`), applies `migrations/`, and drops it afterwards.
//! Run with the dev database up: `make db-up && make backend-test`.

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};
use http_body_util::BodyExt;
use pactora_backend::{config::Config, routes::build_router, state::AppState};
use serde_json::{Value, json};
use sqlx::PgPool;
use stellar_strkey::{Strkey, ed25519::PublicKey};
use tower::ServiceExt;

fn account(seed: u8) -> String {
    Strkey::PublicKeyEd25519(PublicKey([seed; 32]))
        .to_string()
        .as_str()
        .to_owned()
}

fn app(pool: PgPool) -> Router {
    let config = Config {
        database_url: String::new(), // unused: the pool is injected
        database_max_connections: 1,
        host: "127.0.0.1".into(),
        port: 0,
        cors_allowed_origins: vec!["http://localhost:3000".into()],
    };
    build_router(AppState::new(pool), &config)
}

async fn send(app: &Router, req: Request<Body>) -> (StatusCode, Value) {
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes)
            .unwrap_or(Value::String(String::from_utf8_lossy(&bytes).into_owned()))
    };
    (status, body)
}

fn get(uri: &str) -> Request<Body> {
    Request::get(uri).body(Body::empty()).unwrap()
}

fn post_json(uri: &str, body: &Value) -> Request<Body> {
    Request::post(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn valid_trade() -> Value {
    let deadline = chrono::Utc::now() + chrono::Duration::days(10);
    json!({
        "buyer_id": account(1),
        "seller_id": account(2),
        "description": "500 cartons of shea butter, Tamale to Lagos",
        "amount": "2450.75",
        "delivery_deadline": deadline.to_rfc3339(),
    })
}

#[sqlx::test]
async fn health_reports_database_ok(pool: PgPool) {
    let (status, body) = send(&app(pool), get("/health")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
    assert_eq!(body["database"], "ok");
}

#[sqlx::test]
async fn create_then_get_and_list_trade(pool: PgPool) {
    let app = app(pool);

    let (status, created) = send(&app, post_json("/api/v1/trades", &valid_trade())).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["status"], "CREATED");
    assert_eq!(created["asset"], "USDC");
    assert_eq!(created["network"], "testnet");
    assert_eq!(created["amount"], "2450.7500000"); // NUMERIC(20,7) round-trip
    let id = created["id"].as_str().unwrap();

    let (status, fetched) = send(&app, get(&format!("/api/v1/trades/{id}"))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fetched["id"], id);
    assert_eq!(fetched["description"], created["description"]);

    let (status, list) = send(&app, get("/api/v1/trades")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["total"], 1);
    assert_eq!(list["trades"][0]["id"], id);

    let (_, filtered) = send(&app, get("/api/v1/trades?status=FUNDED")).await;
    assert_eq!(filtered["total"], 0);
}

#[sqlx::test]
async fn create_rejects_invalid_payload_with_field_errors(pool: PgPool) {
    let mut body = valid_trade();
    body["seller_id"] = body["buyer_id"].clone();
    body["amount"] = json!("-5");
    body["network"] = json!("mainnet");

    let (status, err) = send(&app(pool), post_json("/api/v1/trades", &body)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(err["error"]["code"], "validation_error");
    let fields: Vec<&str> = err["error"]["details"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["field"].as_str().unwrap())
        .collect();
    assert!(fields.contains(&"seller_id"));
    assert!(fields.contains(&"amount"));
    assert!(fields.contains(&"network"));
}

#[sqlx::test]
async fn create_rejects_malformed_json(pool: PgPool) {
    let req = Request::post("/api/v1/trades")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{not json"))
        .unwrap();
    let (status, err) = send(&app(pool), req).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(err["error"]["code"], "bad_request");
}

#[sqlx::test]
async fn get_unknown_or_invalid_id(pool: PgPool) {
    let app = app(pool);
    let (status, err) = send(
        &app,
        get("/api/v1/trades/00000000-0000-0000-0000-000000000000"),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(err["error"]["code"], "not_found");

    let (status, _) = send(&app, get("/api/v1/trades/not-a-uuid")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[sqlx::test]
async fn list_rejects_bad_pagination(pool: PgPool) {
    let (status, _) = send(&app(pool), get("/api/v1/trades?limit=1000")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test]
async fn database_trigger_blocks_illegal_status_transitions(pool: PgPool) {
    let (_, created) = send(
        &app(pool.clone()),
        post_json("/api/v1/trades", &valid_trade()),
    )
    .await;
    let id: uuid::Uuid = created["id"].as_str().unwrap().parse().unwrap();

    // CREATED -> COMPLETED skips acceptance, funding and shipping.
    let illegal = sqlx::query("UPDATE trades SET status = 'COMPLETED' WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await;
    assert!(illegal.is_err(), "illegal transition was allowed");

    // CREATED -> ACCEPTED is legal and bumps updated_at.
    sqlx::query("UPDATE trades SET status = 'ACCEPTED' WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .expect("legal transition rejected");
}

#[sqlx::test]
async fn assistant_prepares_payment_only_for_buyer_of_accepted_trade(pool: PgPool) {
    let app = app(pool.clone());
    let (_, created) = send(&app, post_json("/api/v1/trades", &valid_trade())).await;
    let id = created["id"].as_str().unwrap().to_string();

    let prepare = |actor: String| json!({ "actor": actor, "action": { "type": "prepare_payment", "trade_id": id } });

    // Still CREATED: not payable yet.
    let (status, _) = send(
        &app,
        post_json("/api/v1/assistant/actions", &prepare(account(1))),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Simulate the seller's on-chain acceptance being recorded.
    sqlx::query("UPDATE trades SET status = 'ACCEPTED' WHERE id = $1::uuid")
        .bind(&id)
        .execute(&pool)
        .await
        .unwrap();

    // Seller cannot prepare the buyer's payment.
    let (status, _) = send(
        &app,
        post_json("/api/v1/assistant/actions", &prepare(account(2))),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Buyer gets an unsigned intent that requires their signature.
    let (status, body) = send(
        &app,
        post_json("/api/v1/assistant/actions", &prepare(account(1))),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["outcome"]["kind"], "payment_intent");
    assert_eq!(body["outcome"]["contract_function"], "fund_trade");
    assert_eq!(body["outcome"]["requires_user_signature"], true);
    assert!(body["outcome"]["unsigned_transaction_xdr"].is_null());
}

#[sqlx::test]
async fn assistant_check_status_lists_next_steps(pool: PgPool) {
    let app = app(pool);
    let (_, created) = send(&app, post_json("/api/v1/trades", &valid_trade())).await;
    let req = json!({
        "actor": account(2),
        "action": { "type": "check_trade_status", "trade_id": created["id"] }
    });
    let (status, body) = send(&app, post_json("/api/v1/assistant/actions", &req)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["outcome"]["status"], "CREATED");
    let steps = body["outcome"]["next_steps"].as_array().unwrap();
    assert!(
        steps
            .iter()
            .any(|s| s["contract_function"] == "accept_trade")
    );

    // Non-participants are refused.
    let outsider = json!({
        "actor": account(9),
        "action": { "type": "check_trade_status", "trade_id": created["id"] }
    });
    let (status, _) = send(&app, post_json("/api/v1/assistant/actions", &outsider)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}
