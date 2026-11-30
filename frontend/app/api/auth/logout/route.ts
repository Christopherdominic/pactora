import { NextResponse } from "next/server";
import { forwardToBackend, getSessionToken, hasSameOrigin, SESSION_COOKIE } from "@/lib/server-api";

export async function POST(request: Request): Promise<Response> {
  if (!hasSameOrigin(request)) {
    return Response.json(
      { error: { code: "forbidden_origin", message: "Request origin is not allowed." } },
      { status: 403 },
    );
  }

  const token = await getSessionToken();
  if (token) {
    const upstream = await forwardToBackend("/api/v1/auth/logout", { method: "POST", token });
    if (!upstream.ok && upstream.status !== 401) {
      return new Response(await upstream.arrayBuffer(), {
        status: upstream.status,
        headers: {
          "Content-Type": upstream.headers.get("content-type") ?? "application/json",
          "Cache-Control": "no-store",
        },
      });
    }
  }

  const response = NextResponse.json({ success: true });
  response.cookies.delete(SESSION_COOKIE);
  return response;
}
