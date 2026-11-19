/**
 * Typed client for the Pactora Rust/Axum API.
 * Works in both Server and Client Components.
 */
import type {
  ApiErrorBody,
  CreateTradeInput,
  FieldError,
  HealthResponse,
  Trade,
  TradeListResponse,
  TradeStatus,
} from "@/types/trade";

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

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  let res: Response;
  try {
    res = await fetch(`${API_BASE_URL}${path}`, {
      ...init,
      headers: { "Content-Type": "application/json", ...init?.headers },
      // Trade data must always be fresh.
      cache: "no-store",
    });
  } catch (err) {
    throw new ApiUnreachableError(err);
  }

  const text = await res.text();
  const body = text ? JSON.parse(text) : null;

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
): Promise<TradeListResponse> {
  const qs = new URLSearchParams();
  if (params.limit !== undefined) qs.set("limit", String(params.limit));
  if (params.offset !== undefined) qs.set("offset", String(params.offset));
  if (params.status) qs.set("status", params.status);
  const suffix = qs.size ? `?${qs}` : "";
  return request<TradeListResponse>(`/api/v1/trades${suffix}`);
}

export function getTrade(id: string): Promise<Trade> {
  return request<Trade>(`/api/v1/trades/${encodeURIComponent(id)}`);
}

export function createTrade(input: CreateTradeInput): Promise<Trade> {
  return request<Trade>("/api/v1/trades", {
    method: "POST",
    body: JSON.stringify(input),
  });
}
