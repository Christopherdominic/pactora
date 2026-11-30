//! Idempotent background indexer for escrow contract events.
//!
//! The indexer is a safety net, not the primary path: user-submitted
//! transactions are verified synchronously. It exists to catch events the
//! backend missed (submit timeout, crash, direct wallet/CLI use) and to keep
//! the database aligned with contract storage. Every RPC event id is stored
//! once; replaying the same ledger range cannot double-apply a transition.

use std::time::Duration;

use crate::services::chain_service;
use crate::state::AppState;
use crate::stellar::xdr;

/// Starts the indexer on the current Tokio runtime. No-op when chain writes
/// are not configured.
pub fn spawn(state: AppState) {
    if !state.stellar.chain_writes_enabled() {
        tracing::info!("contract event indexer disabled: chain configuration incomplete");
        return;
    }
    let interval = Duration::from_secs(state.stellar.indexer_interval_seconds.max(2));
    tokio::spawn(async move {
        tracing::info!(
            contract = %state.stellar.escrow_contract_id,
            interval_secs = interval.as_secs(),
            "contract event indexer started"
        );
        loop {
            if let Err(err) = tick(&state).await {
                tracing::warn!(error = %err, "contract event indexer tick failed");
            }
            tokio::time::sleep(interval).await;
        }
    });
}

async fn tick(state: &AppState) -> crate::errors::AppResult<()> {
    let contract = state.stellar.escrow_contract_id.clone();
    let latest = state.rpc.latest_ledger().await?;

    let stored: Option<(Option<String>, i64)> =
        sqlx::query_as("SELECT cursor, last_ledger FROM indexer_state WHERE contract_id = $1")
            .bind(&contract)
            .fetch_optional(&state.db)
            .await?;

    let start = match stored {
        Some((_, last_ledger)) => (last_ledger + 1).max(0) as u32,
        None => latest.saturating_sub(state.stellar.indexer_lookback_ledgers),
    };
    if start > latest {
        return Ok(());
    }

    let mut start_ledger = Some(start);
    let mut cursor: Option<String> = None;
    // Never advance past a ledger whose events have not been processed. If a
    // page cap is hit, the next tick resumes from the last processed event.
    let mut last_processed = start.saturating_sub(1);
    let mut pages = 0u32;

    loop {
        pages += 1;
        if pages > 50 {
            tracing::warn!(
                "contract event indexer stopped after 50 pages; will continue next tick"
            );
            break;
        }
        let response = match state
            .rpc
            .contract_events(start_ledger, None, cursor.clone(), 100)
            .await
        {
            Ok(r) => r,
            Err(err) => {
                let message = err.to_string();
                if message.contains("ledger range") {
                    // The persisted cursor fell outside the RPC retention
                    // window. Resume within the current window instead of
                    // stalling forever.
                    let resume = latest.saturating_sub(state.stellar.indexer_lookback_ledgers);
                    tracing::warn!(
                        requested = ?start_ledger,
                        resume,
                        "event cursor outside RPC retention; resuming from lookback"
                    );
                    sqlx::query(
                        "INSERT INTO indexer_state (contract_id, cursor, last_ledger, updated_at) \
                         VALUES ($1, NULL, $2, now()) \
                         ON CONFLICT (contract_id) DO UPDATE \
                         SET cursor = NULL, last_ledger = EXCLUDED.last_ledger, updated_at = now()",
                    )
                    .bind(&contract)
                    .bind(resume as i64)
                    .execute(&state.db)
                    .await?;
                    return Ok(());
                }
                return Err(err);
            }
        };

        if response.events.is_empty() {
            // Nothing in [start, latest]: it is safe to advance to the tip.
            last_processed = response.latest_ledger;
            break;
        }
        let count = response.events.len();
        for event in &response.events {
            last_processed = last_processed.max(event.ledger);
            if let Err(err) = process_event(state, event).await {
                tracing::warn!(
                    event_id = %event.id,
                    tx_hash = %event.tx_hash,
                    error = %err,
                    "could not process contract event"
                );
            }
        }

        cursor = response.cursor.clone();
        if count < 100 {
            break;
        }
        // From the second page on, use the cursor only. Some RPC versions
        // reject startLedger together with a cursor.
        start_ledger = None;
    }

    sqlx::query(
        "INSERT INTO indexer_state (contract_id, cursor, last_ledger, updated_at) \
         VALUES ($1, $2, $3, now()) \
         ON CONFLICT (contract_id) DO UPDATE \
         SET cursor = EXCLUDED.cursor, last_ledger = EXCLUDED.last_ledger, updated_at = now()",
    )
    .bind(&contract)
    .bind(&cursor)
    .bind(last_processed as i64)
    .execute(&state.db)
    .await?;

    // Not every contract function emits an event (for example
    // `confirm_delivery` only flips a flag). A bounded sweep of active trades
    // catches those changes and any events missed during a network failure.
    if let Err(err) = reconcile_active_trades(state).await {
        tracing::warn!(error = %err, "active trade reconciliation sweep failed");
    }

    Ok(())
}

async fn reconcile_active_trades(state: &AppState) -> crate::errors::AppResult<()> {
    let trades = sqlx::query_as::<_, crate::models::trade::Trade>(
        "SELECT id, buyer_id, seller_id, description, amount, asset, network, status, \
         delivery_deadline, created_at, updated_at, on_chain_trade_id, escrow_contract_id, \
         arbiter_id, token_contract_id, delivery_confirmed, chain_updated_at \
         FROM trades WHERE escrow_contract_id = $1 AND on_chain_trade_id IS NOT NULL \
           AND status NOT IN ('COMPLETED', 'CANCELLED', 'REFUNDED') \
         ORDER BY chain_updated_at NULLS FIRST LIMIT 50",
    )
    .bind(&state.stellar.escrow_contract_id)
    .fetch_all(&state.db)
    .await?;

    for trade in trades {
        let Some(on_chain_id) = trade.on_chain_trade_id else {
            continue;
        };
        match state.rpc.get_on_chain_trade(on_chain_id as u64).await {
            Ok(Some(chain)) => {
                if let Err(err) = chain_service::apply_chain_state(
                    &state.db,
                    &state.stellar.escrow_contract_id,
                    &trade,
                    &chain,
                )
                .await
                {
                    tracing::warn!(
                        trade_id = %trade.id,
                        on_chain_id,
                        error = %err,
                        "could not reconcile active trade with contract state"
                    );
                }
            }
            Ok(None) => {
                tracing::warn!(
                    trade_id = %trade.id,
                    on_chain_id,
                    "active trade is not readable on-chain"
                );
            }
            Err(err) => {
                tracing::warn!(
                    trade_id = %trade.id,
                    on_chain_id,
                    error = %err,
                    "contract state read failed during reconciliation sweep"
                );
            }
        }
    }

    Ok(())
}

async fn process_event(
    state: &AppState,
    event: &crate::stellar::http_rpc::ContractEvent,
) -> crate::errors::AppResult<()> {
    let inserted = sqlx::query(
        "INSERT INTO contract_events \
         (id, contract_id, ledger, tx_hash, event_index, topic_xdr, value_xdr) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(&event.id)
    .bind(&state.stellar.escrow_contract_id)
    .bind(event.ledger as i64)
    .bind(&event.tx_hash)
    .bind(event.operation_index.map(|i| i as i32))
    .bind(serde_json::to_string(&event.topic).unwrap_or_default())
    .bind(&event.value)
    .execute(&state.db)
    .await?;
    if inserted.rows_affected() == 0 {
        return Ok(()); // already indexed
    }

    let decoded = xdr::decode_status_event(&event.topic, &event.value)?;
    let Some((on_chain_trade_id, status_symbol)) = decoded else {
        sqlx::query("UPDATE contract_events SET processed_at = now() WHERE id = $1")
            .bind(&event.id)
            .execute(&state.db)
            .await?;
        return Ok(());
    };
    let Some(on_chain_status) = crate::stellar::OnChainStatus::from_symbol(&status_symbol) else {
        let message = format!("unknown contract status '{status_symbol}'");
        sqlx::query(
            "UPDATE contract_events SET on_chain_trade_id = $2, processed_at = now(), error = $3 \
             WHERE id = $1",
        )
        .bind(&event.id)
        .bind(on_chain_trade_id as i64)
        .bind(&message)
        .execute(&state.db)
        .await?;
        return Ok(());
    };

    match chain_service::find_by_on_chain_id(
        &state.db,
        &state.stellar.escrow_contract_id,
        on_chain_trade_id as i64,
    )
    .await?
    {
        Some(trade) => {
            // Read contract storage rather than trusting the event payload
            // alone; the event tells us *which* trade to reconcile.
            if let Some(chain) = state.rpc.get_on_chain_trade(on_chain_trade_id).await? {
                chain_service::apply_chain_state(
                    &state.db,
                    &state.stellar.escrow_contract_id,
                    &trade,
                    &chain,
                )
                .await?;
            }
        }
        None => {
            // The event arrived before the submit path mapped the trade; the
            // submit path will apply the same idempotent reconciliation.
        }
    }

    sqlx::query(
        "UPDATE contract_events SET on_chain_trade_id = $2, status = $3, \
         processed_at = now(), error = NULL WHERE id = $1",
    )
    .bind(&event.id)
    .bind(on_chain_trade_id as i64)
    .bind(chain_service::db_status(on_chain_status))
    .execute(&state.db)
    .await?;

    Ok(())
}
