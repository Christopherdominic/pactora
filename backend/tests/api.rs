//! HTTP-level integration tests against a real PostgreSQL database.
//!
//! `#[sqlx::test]` creates a fresh, isolated database per test, applying
//! all migrations automatically. Run with the dev database up:
//! `make db-up && make backend-test`.

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};
use base64::Engine as _;
use ed25519_dalek::{Signer, SigningKey};
use http_body_util::BodyExt;
use pactora_backend::{config::Config, routes::build_router, state::AppState};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use stellar_strkey::{Strkey, ed25519::PublicKey};
use tower::ServiceExt;

#[derive(Clone)]
struct TestApp {
    router: Router,
    pool: PgPool,
}

fn account(seed: u8) -> String {
    Strkey::PublicKeyEd25519(PublicKey([seed; 32]))
        .to_string()
        .as_str()
        .to_owned()
}

fn app(pool: PgPool) -> TestApp {
    let config = Config {
        database_url: String::new(),
        database_max_connections: 1,
        host: "127.0.0.1".into(),
        port: 0,
        cors_allowed_origins: vec!["http://localhost:3000".into()],
        stellar_network: "testnet".into(),
        stellar_rpc_url: "https://soroban-testnet.stellar.org".into(),
        stellar_network_passphrase: "Test SDF Network ; September 2015".into(),
        escrow_contract_id: String::new(), // empty → skip on-chain verification
        usdc_contract_id: String::new(),
        escrow_token_symbol: "USDC".into(),
        escrow_token_decimals: 7,
        escrow_arbiter_address: String::new(),
        stellar_inclusion_fee: 100_000,
        stellar_indexer_interval_seconds: 60,
        stellar_indexer_lookback_ledgers: 500,
    };
    TestApp {
        router: build_router(AppState::new(pool.clone(), &config), &config),
        pool,
    }
}

async fn send(app: &TestApp, mut req: Request<Body>) -> (StatusCode, Value) {
    let (mut parts, body) = req.into_parts();
    let body_bytes = body.collect().await.unwrap().to_bytes();
    let body_json = serde_json::from_slice::<Value>(&body_bytes).ok();
    let actor = parts
        .headers
        .remove("x-actor-address")
        .and_then(|v| v.to_str().ok().map(str::to_owned))
        .or_else(|| {
            body_json
                .as_ref()?
                .get("actor")?
                .as_str()
                .map(str::to_owned)
        })
        .unwrap_or_else(|| account(1));
    let token = format!("integration-test-session-{actor}");
    let token_hash = format!("{:x}", Sha256::digest(token.as_bytes()));
    sqlx::query(
        "INSERT INTO users (address) VALUES ($1) \
         ON CONFLICT (address) DO UPDATE SET updated_at = now()",
    )
    .bind(&actor)
    .execute(&app.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO sessions (user_id, token_hash, expires_at) \
         SELECT id, $2, now() + interval '1 hour' FROM users WHERE address = $1 \
         ON CONFLICT (token_hash) DO UPDATE SET expires_at = now() + interval '1 hour'",
    )
    .bind(&actor)
    .bind(token_hash)
    .execute(&app.pool)
    .await
    .unwrap();
    parts.headers.insert(
        header::AUTHORIZATION,
        format!("Bearer {token}").parse().unwrap(),
    );
    req = Request::from_parts(parts, Body::from(body_bytes));
    let res = app.router.clone().oneshot(req).await.unwrap();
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

async fn send_raw(app: &TestApp, req: Request<Body>) -> (StatusCode, Value) {
    let response = app.router.clone().oneshot(req).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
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

fn post_as(uri: &str, body: &Value, actor: &str) -> Request<Body> {
    Request::post(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .header("x-actor-address", actor)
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

// ---------------------------------------------------------------------------
// Existing tests (preserved, updated for new AppState)
// ---------------------------------------------------------------------------

#[sqlx::test]
async fn health_reports_database_ok(pool: PgPool) {
    let (status, body) = send(&app(pool), get("/health")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
    assert_eq!(body["database"], "ok");
}

#[sqlx::test]
async fn wallet_challenge_is_single_use_and_scopes_api_session(pool: PgPool) {
    let app = app(pool);
    let signing_key = SigningKey::from_bytes(&[17; 32]);
    let address = Strkey::PublicKeyEd25519(PublicKey(signing_key.verifying_key().to_bytes()))
        .to_string()
        .as_str()
        .to_owned();

    let (status, challenge) = send_raw(
        &app,
        post_json("/api/v1/auth/challenge", &json!({ "address": address })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{challenge}");
    let message = challenge["message"].as_str().unwrap();
    let mut payload = b"Stellar Signed Message:\n".to_vec();
    payload.extend_from_slice(message.as_bytes());
    let message_hash = Sha256::digest(payload);
    let signature = signing_key.sign(&message_hash);
    let signature = base64::engine::general_purpose::STANDARD.encode(signature.to_bytes());
    let login_request = json!({
        "address": address,
        "nonce": challenge["nonce"],
        "signature": signature,
    });

    let (status, session) = send_raw(&app, post_json("/api/v1/auth/login", &login_request)).await;
    assert_eq!(status, StatusCode::OK, "{session}");
    assert_eq!(session["token_type"], "Bearer");

    let authenticated = Request::get("/api/v1/trades")
        .header(
            header::AUTHORIZATION,
            format!("Bearer {}", session["access_token"].as_str().unwrap()),
        )
        .body(Body::empty())
        .unwrap();
    let (status, list) = send_raw(&app, authenticated).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(list["total"], 0);

    let session_request = Request::get("/api/v1/auth/session")
        .header(
            header::AUTHORIZATION,
            format!("{} {}", "Bearer", session["access_token"].as_str().unwrap()),
        )
        .body(Body::empty())
        .unwrap();
    let (status, current_session) = send_raw(&app, session_request).await;
    assert_eq!(status, StatusCode::OK, "{current_session}");
    assert_eq!(current_session["address"], address);

    let (status, replay_error) =
        send_raw(&app, post_json("/api/v1/auth/login", &login_request)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{replay_error}");

    let logout_request = Request::post("/api/v1/auth/logout")
        .header(
            header::AUTHORIZATION,
            format!("{} {}", "Bearer", session["access_token"].as_str().unwrap()),
        )
        .body(Body::empty())
        .unwrap();
    let (status, _) = send_raw(&app, logout_request).await;
    assert_eq!(status, StatusCode::OK);

    let revoked_request = Request::get("/api/v1/trades")
        .header(
            header::AUTHORIZATION,
            format!("{} {}", "Bearer", session["access_token"].as_str().unwrap()),
        )
        .body(Body::empty())
        .unwrap();
    let (status, revoked) = send_raw(&app, revoked_request).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{revoked}");
}

#[sqlx::test]
async fn create_then_get_and_list_trade(pool: PgPool) {
    let app = app(pool);
    let (status, created) = send(&app, post_json("/api/v1/trades", &valid_trade())).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["status"], "CREATED");
    assert_eq!(created["asset"], "USDC");
    assert_eq!(created["network"], "testnet");
    assert_eq!(created["amount"], "2450.7500000");
    let id = created["id"].as_str().unwrap();

    let (status, fetched) = send(&app, get(&format!("/api/v1/trades/{id}"))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fetched["id"], id);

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

    let illegal = sqlx::query("UPDATE trades SET status = 'COMPLETED' WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await;
    assert!(illegal.is_err(), "illegal transition was allowed");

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

    let (status, _) = send(
        &app,
        post_json("/api/v1/assistant/actions", &prepare(account(1))),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    sqlx::query("UPDATE trades SET status = 'ACCEPTED' WHERE id = $1::uuid")
        .bind(&id)
        .execute(&pool)
        .await
        .unwrap();

    let (status, _) = send(
        &app,
        post_json("/api/v1/assistant/actions", &prepare(account(2))),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, body) = send(
        &app,
        post_json("/api/v1/assistant/actions", &prepare(account(1))),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["outcome"]["kind"], "payment_intent");
    assert_eq!(body["outcome"]["requires_user_signature"], true);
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

    let outsider = json!({
        "actor": account(9),
        "action": { "type": "check_trade_status", "trade_id": created["id"] }
    });
    let (status, _) = send(&app, post_json("/api/v1/assistant/actions", &outsider)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn lifecycle_writes_fail_closed_without_chain_verification(pool: PgPool) {
    let app = app(pool);
    let (_, trade) = send(&app, post_json("/api/v1/trades", &valid_trade())).await;
    let id = trade["id"].as_str().unwrap();

    for (path, body, actor) in [
        (format!("/api/v1/trades/{id}/accept"), json!({}), account(2)),
        (
            format!("/api/v1/trades/{id}/fund"),
            json!({ "tx_hash": "a".repeat(64) }),
            account(1),
        ),
        (format!("/api/v1/trades/{id}/ship"), json!({}), account(2)),
        (
            format!("/api/v1/trades/{id}/confirm-delivery"),
            json!({}),
            account(1),
        ),
        (
            format!("/api/v1/trades/{id}/dispute"),
            json!({}),
            account(1),
        ),
        (format!("/api/v1/trades/{id}/refund"), json!({}), account(1)),
        (format!("/api/v1/trades/{id}/cancel"), json!({}), account(1)),
    ] {
        let (status, error) = send(&app, post_as(&path, &body, &actor)).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{path}: {error}");
        assert_eq!(error["error"]["code"], "service_unavailable");
    }

    let (status, unchanged) = send(&app, get(&format!("/api/v1/trades/{id}"))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(unchanged["status"], "CREATED");
    let (status, transactions) =
        send(&app, get(&format!("/api/v1/transactions?trade_id={id}"))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(transactions["total"], 0);
}

/// The hash unique constraint is the last line of defence against recording the
/// same Stellar transaction twice (for example after a retry or a replayed
/// envelope). It is deferred, so the violation surfaces at commit.
#[sqlx::test]
async fn duplicate_transaction_hash_is_rejected(pool: PgPool) {
    let app = app(pool);
    let (_, trade) = send(&app, post_json("/api/v1/trades", &valid_trade())).await;
    let trade_id: uuid::Uuid = trade["id"].as_str().unwrap().parse().unwrap();
    let hash = "b".repeat(64);

    sqlx::query(
        "INSERT INTO transactions (trade_id, kind, network, tx_hash, status) \
         VALUES ($1, 'ACCEPTANCE', 'testnet', $2, 'PENDING')",
    )
    .bind(trade_id)
    .bind(&hash)
    .execute(&app.pool)
    .await
    .unwrap();

    let duplicate = sqlx::query(
        "INSERT INTO transactions (trade_id, kind, network, tx_hash, status) \
         VALUES ($1, 'SHIPMENT', 'testnet', $2, 'PENDING')",
    )
    .bind(trade_id)
    .bind(&hash)
    .execute(&app.pool)
    .await;

    assert!(
        duplicate.is_err(),
        "the same Stellar hash must not be recorded twice"
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM transactions WHERE tx_hash = $1")
        .bind(&hash)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

/// The indexer relies on the event id primary key plus `ON CONFLICT DO NOTHING`
/// so that re-reading a ledger page never duplicates events or re-applies a
/// transition.
#[sqlx::test]
async fn contract_events_are_inserted_once(pool: PgPool) {
    let app = app(pool);
    let event_id = "0000000001-0000000002";
    let insert = "INSERT INTO contract_events \
         (id, contract_id, ledger, tx_hash, event_index, topic_xdr, value_xdr) \
         VALUES ($1, $2, 1, $3, 0, 'topic', 'value') \
         ON CONFLICT (id) DO NOTHING";

    for _ in 0..3 {
        sqlx::query(insert)
            .bind(event_id)
            .bind("CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA")
            .bind("c".repeat(64))
            .execute(&app.pool)
            .await
            .unwrap();
    }

    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM contract_events WHERE id = $1")
        .bind(event_id)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(count, 1, "replayed events must be stored exactly once");
}
