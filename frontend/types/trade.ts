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

/** Contract status as stored by the deployed Soroban escrow. */
export type OnChainStatus =
  | "Created"
  | "Accepted"
  | "Funded"
  | "Shipped"
  | "Completed"
  | "Cancelled"
  | "Disputed"
  | "Refunded";

/** Live contract storage for an escrowed trade. */
export interface OnChainTrade {
  on_chain_id: number;
  buyer: string;
  seller: string;
  arbiter: string;
  /** Stellar Asset Contract address, e.g. the USDC SAC. */
  token: string;
  /** Amount in the token's base units (7 decimals for USDC). */
  amount_stroops: number;
  status: OnChainStatus;
  /** Unix seconds. */
  delivery_deadline: number;
  delivery_confirmed: boolean;
}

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
  /** Soroban trade id once `create_trade` has been confirmed. */
  on_chain_trade_id?: number | null;
  escrow_contract_id?: string | null;
  /** Third-party arbiter recorded on-chain for disputes. */
  arbiter_id?: string | null;
  token_contract_id?: string | null;
  delivery_confirmed?: boolean;
  chain_updated_at?: string | null;
}

export interface TradeListResponse {
  trades: Trade[];
  limit: number;
  offset: number;
  total: number;
}

export interface ChainStateResponse {
  trade_id: string;
  on_chain_trade_id: number | null;
  escrow_contract_id: string | null;
  on_chain: OnChainTrade | null;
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
