import { NextResponse } from "next/server";
import { forwardToBackend, getSessionToken, SESSION_COOKIE } from "@/lib/server-api";

export async function GET(): Promise<Response> {
  const token = await getSessionToken();
  if (!token) {
    return Response.json(
      { error: { code: "unauthorized", message: "No wallet session." } },
      { status: 401 },
    );
  }

  const upstream = await forwardToBackend("/api/v1/auth/session", { token });
  if (upstream.status === 401) {
    const response = NextResponse.json(
      { error: { code: "unauthorized", message: "Wallet session expired." } },
      { status: 401 },
    );
    response.cookies.delete(SESSION_COOKIE);
    return response;
  }
  return new Response(await upstream.arrayBuffer(), {
    status: upstream.status,
    headers: {
      "Content-Type": upstream.headers.get("content-type") ?? "application/json",
      "Cache-Control": "no-store",
    },
  });
}
