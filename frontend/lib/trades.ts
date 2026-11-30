/**
 * Server-side data loading with an honest fallback: if the API is down, pages
 * show demo data *and say so*. Live and demo data are never mixed.
 */
import { ApiError, ApiUnreachableError, getTrade, listTrades, listTransactions } from "@/lib/api";
import { demoTransactions, demoTrades, isDemoId } from "@/lib/demo-data";
import { ACTIVE_STATUSES, FUNDED_STATUSES } from "@/lib/lifecycle";
import type { Trade } from "@/types/trade";
import type { Transaction } from "@/types/transaction";
import { cookies } from "next/headers";

export type DataSource = "live" | "demo";

export type TradesResult =
  | { source: "live"; trades: Trade[]; total: number; fallbackReason?: undefined }
  | { source: "demo"; trades: Trade[]; total: number; fallbackReason?: string }
  | { source: "signed_out" };

export async function loadTrades(opts: { forceDemo?: boolean } = {}): Promise<TradesResult> {
  if (opts.forceDemo) {
    return { source: "demo", trades: demoTrades, total: demoTrades.length };
  }
  try {
    const accessToken = (await cookies()).get("pactora_session")?.value;
    const res = await listTrades({ limit: 100 }, accessToken);
    return { source: "live", trades: res.trades, total: res.total };
  } catch (err) {
    if (err instanceof ApiError && err.status === 401) {
      // Not signed in is not an outage. Do not show someone else's demo trades
      // as if they were the visitor's data.
      return { source: "signed_out" };
    }
    const fallbackReason =
      err instanceof ApiUnreachableError
        ? "The Pactora API is not reachable."
        : err instanceof ApiError
          ? `The API returned an error (${err.code}).`
          : "Unexpected error loading trades.";
    return {
      source: "demo",
      trades: demoTrades,
      total: demoTrades.length,
      fallbackReason,
    };
  }
}

export type TradeResult =
  | { kind: "found"; source: DataSource; trade: Trade }
  | { kind: "not_found" }
  | { kind: "signed_out" }
  | { kind: "unavailable"; message: string };

export async function loadTrade(id: string): Promise<TradeResult> {
  if (isDemoId(id)) {
    const trade = demoTrades.find((t) => t.id === id);
    return trade ? { kind: "found", source: "demo", trade } : { kind: "not_found" };
  }
  try {
    const accessToken = (await cookies()).get("pactora_session")?.value;
    return { kind: "found", source: "live", trade: await getTrade(id, accessToken) };
  } catch (err) {
    if (err instanceof ApiError && err.status === 401) {
      return { kind: "signed_out" };
    }
    if (err instanceof ApiError && (err.status === 404 || err.status === 400)) {
      return { kind: "not_found" };
    }
    return {
      kind: "unavailable",
      message: err instanceof Error ? err.message : "Unknown error",
    };
  }
}

export type TransactionsResult =
  | { source: "live"; transactions: Transaction[]; fallbackReason?: undefined }
  | { source: "demo"; transactions: Transaction[]; fallbackReason?: string }
  | { source: "signed_out" };

/** Loads the signed-in wallet's transactions across all of its trades. */
export async function loadTransactions(): Promise<TransactionsResult> {
  try {
    const accessToken = (await cookies()).get("pactora_session")?.value;
    const result = await listTransactions({ limit: 100 }, accessToken);
    return { source: "live", transactions: result.transactions };
  } catch (err) {
    if (err instanceof ApiError && err.status === 401) {
      return { source: "signed_out" };
    }
    const fallbackReason =
      err instanceof ApiUnreachableError
        ? "The Pactora API is not reachable."
        : err instanceof ApiError
          ? `The API returned an error (${err.code}).`
          : "Unexpected error loading transactions.";
    return {
      source: "demo",
      transactions: demoTransactions,
      fallbackReason,
    };
  }
}

export interface TradeTransactionsResult {
  transactions: Transaction[];
  /** Why transactions could not be loaded, if they could not. */
  error?: string;
}

/** Loads the escrow transactions recorded for a live trade. */
export async function loadTradeTransactions(tradeId: string): Promise<TradeTransactionsResult> {
  if (isDemoId(tradeId)) {
    return { transactions: [] };
  }
  try {
    const accessToken = (await cookies()).get("pactora_session")?.value;
    const result = await listTransactions({ trade_id: tradeId, limit: 50 }, accessToken);
    return { transactions: result.transactions };
  } catch (err) {
    return {
      transactions: [],
      error: err instanceof ApiError ? err.message : "Transaction history is unavailable.",
    };
  }
}

export interface DashboardStats {
  activeTrades: number;
  /** Sum of amounts for trades whose funds entered escrow (per asset). */
  volumeByAsset: Record<string, number>;
  pendingConfirmations: number;
}

/**
 * Computed client-side from the loaded trades. Fine for the starter app;
 * should move to a backend aggregate endpoint once volumes grow.
 */
export function computeStats(trades: Trade[]): DashboardStats {
  const volumeByAsset: Record<string, number> = {};
  for (const t of trades) {
    if (FUNDED_STATUSES.includes(t.status)) {
      volumeByAsset[t.asset] = (volumeByAsset[t.asset] ?? 0) + Number(t.amount);
    }
  }
  return {
    activeTrades: trades.filter((t) => ACTIVE_STATUSES.includes(t.status)).length,
    volumeByAsset,
    pendingConfirmations: trades.filter((t) => t.status === "SHIPPED").length,
  };
}
