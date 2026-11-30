/**
 * Typed client for the Pactora Rust/Axum API.
 * Works in both Server and Client Components.
 */
import type {
  ApiErrorBody,
  ChainStateResponse,
  CreateTradeInput,
  FieldError,
  HealthResponse,
  Trade,
  TradeListResponse,
  TradeStatus,
} from "@/types/trade";
import type {
  PreparedTransaction,
  SubmitTransactionResponse,
  Transaction,
  TransactionListResponse,
} from "@/types/transaction";

export const API_BASE_URL = (
  process.env.NEXT_PUBLIC_API_BASE_URL ?? "http://localhost:8080"
).replace(/\/$/, "");

/** Error returned by the API in its structured JSON shape. */
export class ApiError extends Error {
  constructor(
    public readonly status: number,
    public readonly code: string,
    message: string,
    public readonly details: FieldError[] = [],
  ) {
    super(message);
    this.name = "ApiError";
  }
}

/** The API could not be reached at all (server down, CORS, network). */
export class ApiUnreachableError extends Error {
  constructor(cause: unknown) {
    super(`Pactora API is unreachable at ${API_BASE_URL}`, { cause });
    this.name = "ApiUnreachableError";
  }
}

async function request<T>(path: string, init?: RequestInit, accessToken?: string): Promise<T> {
  let res: Response;
  try {
    const url = typeof window === "undefined" ? `${API_BASE_URL}${path}` : `/api/backend${path}`;
    res = await fetch(url, {
      ...init,
      headers: {
        "Content-Type": "application/json",
        ...(accessToken ? { Authorization: `Bearer ${accessToken}` } : {}),
        ...init?.headers,
      },
      // Trade data must always be fresh.
      cache: "no-store",
    });
  } catch (err) {
    throw new ApiUnreachableError(err);
  }

  const text = await res.text();
  let body: unknown = null;
  if (text) {
    try {
      body = JSON.parse(text);
    } catch {
      // A proxy or gateway may return HTML/plain text. Fall through to the
      // generic status error instead of misreporting this as a network outage.
      body = null;
    }
  }

  if (!res.ok) {
    const err = (body as ApiErrorBody | null)?.error;
    throw new ApiError(
      res.status,
      err?.code ?? "unknown_error",
      err?.message ?? `Request failed with status ${res.status}`,
      err?.details ?? [],
    );
  }
  return body as T;
}

export function getHealth(): Promise<HealthResponse> {
  return request<HealthResponse>("/health");
}

export function listTrades(
  params: { limit?: number; offset?: number; status?: TradeStatus } = {},
  accessToken?: string,
): Promise<TradeListResponse> {
  const qs = new URLSearchParams();
  if (params.limit !== undefined) qs.set("limit", String(params.limit));
  if (params.offset !== undefined) qs.set("offset", String(params.offset));
  if (params.status) qs.set("status", params.status);
  const suffix = qs.size ? `?${qs}` : "";
  return request<TradeListResponse>(`/api/v1/trades${suffix}`, undefined, accessToken);
}

export function getTrade(id: string, accessToken?: string): Promise<Trade> {
  return request<Trade>(`/api/v1/trades/${encodeURIComponent(id)}`, undefined, accessToken);
}

export function createTrade(input: CreateTradeInput): Promise<Trade> {
  return request<Trade>("/api/v1/trades", {
    method: "POST",
    body: JSON.stringify(input),
  });
}

/** Lifecycle actions the escrow contract exposes after trade creation. */
export const CHAIN_ACTIONS = [
  "accept",
  "fund",
  "ship",
  "confirm-delivery",
  "dispute",
  "refund",
  "cancel",
  "release",
] as const;

export type ChainAction = (typeof CHAIN_ACTIONS)[number];

/** Live contract storage for a trade, read through Soroban RPC. */
export function getTradeChain(id: string, accessToken?: string): Promise<ChainStateResponse> {
  return request<ChainStateResponse>(
    `/api/v1/trades/${encodeURIComponent(id)}/chain`,
    undefined,
    accessToken,
  );
}

/**
 * Asks the backend to simulate and assemble an unsigned Soroban call. The
 * result must be signed by the connected wallet; the backend never signs.
 */
export function prepareEscrowCreation(id: string): Promise<PreparedTransaction> {
  return request<PreparedTransaction>(`/api/v1/trades/${encodeURIComponent(id)}/create-escrow`, {
    method: "POST",
    body: "{}",
  });
}

export function prepareChainAction(id: string, action: ChainAction): Promise<PreparedTransaction> {
  return request<PreparedTransaction>(`/api/v1/trades/${encodeURIComponent(id)}/${action}`, {
    method: "POST",
    body: "{}",
  });
}

/** Submits a wallet-signed envelope for verification and on-chain submission. */
export function submitTransaction(
  transactionId: string,
  signedXdr: string,
): Promise<SubmitTransactionResponse> {
  return request<SubmitTransactionResponse>(
    `/api/v1/transactions/${encodeURIComponent(transactionId)}/submit`,
    { method: "POST", body: JSON.stringify({ signed_xdr: signedXdr }) },
  );
}

export function listTransactions(
  params: { trade_id?: string; limit?: number; offset?: number } = {},
  accessToken?: string,
): Promise<TransactionListResponse> {
  const qs = new URLSearchParams();
  if (params.trade_id) qs.set("trade_id", params.trade_id);
  if (params.limit !== undefined) qs.set("limit", String(params.limit));
  if (params.offset !== undefined) qs.set("offset", String(params.offset));
  const suffix = qs.size ? `?${qs}` : "";
  return request<TransactionListResponse>(`/api/v1/transactions${suffix}`, undefined, accessToken);
}

export function getTransaction(id: string, accessToken?: string): Promise<Transaction> {
  return request<Transaction>(
    `/api/v1/transactions/${encodeURIComponent(id)}`,
    undefined,
    accessToken,
  );
}
