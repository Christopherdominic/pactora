/**
 * On-chain transaction record as the UI expects it.
 * NOTE: the backend does not track transactions yet; only demo data uses this.
 */
export type TransactionKind = "ESCROW_FUNDING" | "PAYMENT_RELEASE" | "REFUND";

export type TransactionStatus = "PENDING" | "CONFIRMED" | "FAILED";

export interface Transaction {
  id: string;
  trade_id: string;
  kind: TransactionKind;
  amount: string;
  asset: string;
  network: string;
  status: TransactionStatus;
  /** 64-char hex Stellar transaction hash. */
  tx_hash: string;
  created_at: string;
}
