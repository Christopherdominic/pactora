import { NextResponse } from "next/server";
import { forwardToBackend, hasSameOrigin, SESSION_COOKIE } from "@/lib/server-api";

type LoginResponse = { access_token: string; expires_at: string };

export async function POST(request: Request): Promise<Response> {
  if (!hasSameOrigin(request)) {
    return Response.json(
      { error: { code: "forbidden_origin", message: "Request origin is not allowed." } },
      { status: 403 },
    );
  }

  const upstream = await forwardToBackend("/api/v1/auth/login", {
    method: "POST",
    body: await request.arrayBuffer(),
  });
  if (!upstream.ok) {
    const body = await upstream.arrayBuffer();
    return new Response(body, {
      status: upstream.status,
      headers: {
        "Content-Type": upstream.headers.get("content-type") ?? "application/json",
        "Cache-Control": "no-store",
      },
    });
  }

  const result = (await upstream.json()) as Partial<LoginResponse>;
  const expiresAt = result.expires_at ? Date.parse(result.expires_at) : NaN;
  if (
    typeof result.access_token !== "string" ||
    !result.access_token ||
    !Number.isFinite(expiresAt) ||
    expiresAt <= Date.now()
  ) {
    return Response.json(
      { error: { code: "invalid_auth_response", message: "The API returned an invalid session." } },
      { status: 502 },
    );
  }

  const response = NextResponse.json({ expires_at: result.expires_at });
  // Only mark the cookie Secure when the browser is actually on HTTPS. A
  // production build served over plain HTTP on a LAN address would otherwise
  // set a cookie the browser silently drops, making sign-in look broken.
  const forwardedProtocol = request.headers.get("x-forwarded-proto")?.split(",")[0].trim();
  const isHttps = forwardedProtocol
    ? forwardedProtocol === "https"
    : new URL(request.url).protocol === "https:";
  response.cookies.set(SESSION_COOKIE, result.access_token, {
    httpOnly: true,
    secure: isHttps,
    sameSite: "strict",
    path: "/",
    expires: new Date(expiresAt),
  });
  response.headers.set("Cache-Control", "no-store");
  return response;
}
