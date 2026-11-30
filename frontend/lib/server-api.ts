import "server-only";

import { cookies } from "next/headers";
import { API_BASE_URL } from "@/lib/api";

export const SESSION_COOKIE = "pactora_session";

export function hasSameOrigin(request: Request): boolean {
  const origin = request.headers.get("origin");
  const host = request.headers.get("x-forwarded-host") ?? request.headers.get("host");
  if (!origin || !host) return false;

  try {
    const originUrl = new URL(origin);
    const forwardedProtocol = request.headers.get("x-forwarded-proto")?.split(",")[0].trim();
    const protocol = forwardedProtocol ? `${forwardedProtocol}:` : new URL(request.url).protocol;
    return originUrl.host.toLowerCase() === host.toLowerCase() && originUrl.protocol === protocol;
  } catch {
    return false;
  }
}

export async function getSessionToken(): Promise<string | undefined> {
  return (await cookies()).get(SESSION_COOKIE)?.value;
}

export async function forwardToBackend(
  path: string,
  options: { method?: "GET" | "POST"; body?: BodyInit; token?: string } = {},
): Promise<Response> {
  try {
    return await fetch(`${API_BASE_URL}${path}`, {
      method: options.method ?? "GET",
      headers: {
        ...(options.body ? { "Content-Type": "application/json" } : {}),
        ...(options.token ? { Authorization: `Bearer ${options.token}` } : {}),
      },
      body: options.body,
      cache: "no-store",
      redirect: "manual",
    });
  } catch {
    return Response.json(
      { error: { code: "api_unreachable", message: "The Pactora API is unavailable." } },
      { status: 503 },
    );
  }
}

export async function copyBackendResponse(response: Response): Promise<Response> {
  return new Response(await response.arrayBuffer(), {
    status: response.status,
    headers: {
      "Content-Type": response.headers.get("content-type") ?? "application/json",
      "Cache-Control": "no-store",
    },
  });
}
