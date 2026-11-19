/**
 * Server-side data loading with an honest fallback: if the API is down, pages
 * show demo data *and say so*. Live and demo data are never mixed.
 */
import { ApiError, ApiUnreachableError, getTrade, listTrades } from "@/lib/api";
import { demoTrades, isDemoId } from "@/lib/demo-data";
import { ACTIVE_STATUSES, FUNDED_STATUSES } from "@/lib/lifecycle";
import type { Trade } from "@/types/trade";

export type DataSource = "live" | "demo";

export interface TradesResult {
  source: DataSource;
  trades: Trade[];
  total: number;
  /** Why we fell back to demo data, if we did. */
  fallbackReason?: string;
}

export async function loadTrades(opts: { forceDemo?: boolean } = {}): Promise<TradesResult> {
  if (opts.forceDemo) {
    return { source: "demo", trades: demoTrades, total: demoTrades.length };
  }
  try {
    const res = await listTrades({ limit: 100 });
    return { source: "live", trades: res.trades, total: res.total };
  } catch (err) {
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
  | { kind: "unavailable"; message: string };

export async function loadTrade(id: string): Promise<TradeResult> {
  if (isDemoId(id)) {
    const trade = demoTrades.find((t) => t.id === id);
    return trade ? { kind: "found", source: "demo", trade } : { kind: "not_found" };
  }
  try {
    return { kind: "found", source: "live", trade: await getTrade(id) };
  } catch (err) {
    if (err instanceof ApiError && (err.status === 404 || err.status === 400)) {
      return { kind: "not_found" };
    }
    return {
      kind: "unavailable",
      message: err instanceof Error ? err.message : "Unknown error",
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
