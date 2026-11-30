import { copyBackendResponse, forwardToBackend, hasSameOrigin } from "@/lib/server-api";

export async function POST(request: Request): Promise<Response> {
  if (!hasSameOrigin(request)) {
    return Response.json(
      { error: { code: "forbidden_origin", message: "Request origin is not allowed." } },
      { status: 403 },
    );
  }

  const response = await forwardToBackend("/api/v1/auth/challenge", {
    method: "POST",
    body: await request.arrayBuffer(),
  });
  return copyBackendResponse(response);
}
