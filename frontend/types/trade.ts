/**
 * API contract types. These mirror the Rust models in
 * `backend/src/models/trade.rs` — keep them in sync when either side changes.
 */

export const TRADE_STATUSES = [
  "CREATED",
  "ACCEPTED",
  "FUNDED",
  "SHIPPED",
  "COMPLETED",
  "CANCELLED",
  "DISPUTED",
  "REFUNDED",
] as const;

export type TradeStatus = (typeof TRADE_STATUSES)[number];

export interface Trade {
  id: string;
  /** Stellar address (G... account or C... smart-wallet contract). */
  buyer_id: string;
  seller_id: string;
  description: string;
  /** Decimal string with up to 7 places, e.g. "1500.0000000". Never a float. */
  amount: string;
  asset: string;
  network: string;
  status: TradeStatus;
  /** ISO-8601 timestamps (UTC). */
  delivery_deadline: string;
  created_at: string;
  updated_at: string;
}

export interface TradeListResponse {
  trades: Trade[];
  limit: number;
  offset: number;
  total: number;
}

export interface CreateTradeInput {
  buyer_id: string;
  seller_id: string;
  description: string;
  amount: string;
  asset?: string;
  network?: string;
  delivery_deadline: string;
}

export interface FieldError {
  field: string;
  message: string;
}

export interface ApiErrorBody {
  error: {
    code: string;
    message: string;
    details?: FieldError[];
  };
}

export interface HealthResponse {
  status: "ok" | "degraded";
  database: "ok" | "unavailable";
  version: string;
}
