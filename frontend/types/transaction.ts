/**
 * On-chain transaction record as the API returns it.
 */
import type { OnChainTrade, Trade } from "@/types/trade";

export type TransactionKind =
  | "TRADE_CREATION"
  | "ESCROW_FUNDING"
  | "PAYMENT_RELEASE"
  | "REFUND"
  | "ACCEPTANCE"
  | "SHIPMENT"
  | "DELIVERY_CONFIRMATION"
  | "DISPUTE"
  | "CANCELLATION";

export type TransactionStatus = "PENDING" | "CONFIRMED" | "FAILED";

export interface Transaction {
  id: string;
  trade_id: string;
  kind: TransactionKind;
  amount: string | null;
  asset: string | null;
  network: string;
  status: TransactionStatus;
  /** 64-char hex Stellar transaction hash, once submitted. */
  tx_hash: string | null;
  /** Base64 envelope while the transaction is prepared and unsigned. */
  unsigned_xdr?: string | null;
  signer_id?: string | null;
  error_message?: string | null;
  submitted_at?: string | null;
  confirmed_at?: string | null;
  created_at: string;
  updated_at?: string | null;
}

export interface TransactionListResponse {
  transactions: Transaction[];
  total: number;
}

/** Response from the backend's lifecycle preparation endpoints. */
export interface PreparedTransaction {
  transaction: Transaction;
  /** Base64 `TransactionEnvelope` with no signatures, to hand to the connected wallet. */
  unsigned_xdr: string;
  network_passphrase: string;
  escrow_contract_id: string;
  on_chain_trade_id: number | null;
  contract_function: string;
}

export interface SubmitTransactionResponse {
  transaction: Transaction;
  trade: Trade;
  on_chain: OnChainTrade | null;
}
