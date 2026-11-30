import {
  copyBackendResponse,
  forwardToBackend,
  getSessionToken,
  hasSameOrigin,
} from "@/lib/server-api";

type RouteContext = { params: Promise<{ path: string[] }> };

const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i;

const LIFECYCLE_ACTIONS = new Set([
  "create-escrow",
  "accept",
  "fund",
  "ship",
  "confirm-delivery",
  "dispute",
  "refund",
  "cancel",
  "release",
]);

function isAllowed(path: string[], method: string): boolean {
  if (path[0] !== "api" || path[1] !== "v1") return false;

  if (path.length === 3 && path[2] === "trades") {
    return method === "GET" || method === "POST";
  }
  if (path.length === 4 && path[2] === "trades" && UUID_RE.test(path[3])) {
    return method === "GET";
  }
  if (path.length === 5 && path[2] === "trades" && UUID_RE.test(path[3]) && path[4] === "chain") {
    return method === "GET";
  }
  if (
    path.length === 5 &&
    path[2] === "trades" &&
    UUID_RE.test(path[3]) &&
    LIFECYCLE_ACTIONS.has(path[4])
  ) {
    return method === "POST";
  }

  if (path.length === 3 && path[2] === "transactions") return method === "GET";
  if (path.length === 4 && path[2] === "transactions" && UUID_RE.test(path[3])) {
    return method === "GET";
  }
  if (
    path.length === 5 &&
    path[2] === "transactions" &&
    UUID_RE.test(path[3]) &&
    path[4] === "submit"
  ) {
    return method === "POST";
  }

  return path.join("/") === "api/v1/assistant/actions" && method === "POST";
}

async function proxy(
  request: Request,
  context: RouteContext,
  method: "GET" | "POST",
): Promise<Response> {
  if (method === "POST" && !hasSameOrigin(request)) {
    return Response.json(
      { error: { code: "forbidden_origin", message: "Request origin is not allowed." } },
      { status: 403 },
    );
  }

  const { path } = await context.params;
  if (!isAllowed(path, method)) {
    return Response.json(
      { error: { code: "not_found", message: "API route not found." } },
      { status: 404 },
    );
  }

  const token = await getSessionToken();
  if (!token) {
    return Response.json(
      { error: { code: "unauthorized", message: "Connect a Stellar wallet to continue." } },
      { status: 401 },
    );
  }

  const suffix = new URL(request.url).search;
  const body = method === "POST" ? await request.arrayBuffer() : undefined;
  const response = await forwardToBackend(`/${path.map(encodeURIComponent).join("/")}${suffix}`, {
    method,
    body,
    token,
  });
  return copyBackendResponse(response);
}

export function GET(request: Request, context: RouteContext) {
  return proxy(request, context, "GET");
}

export function POST(request: Request, context: RouteContext) {
  return proxy(request, context, "POST");
}
