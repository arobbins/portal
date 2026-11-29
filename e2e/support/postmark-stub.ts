import { createServer, type IncomingMessage, type ServerResponse } from "node:http";

type Json = Record<string, unknown>;
type Outcome = "agree" | "refuse" | "unreachable";

const PORT = Number(process.env.POSTMARK_STUB_PORT);
const PUBLIC_URL = `http://127.0.0.1:${PORT}`;

const outcomes = new Map<string, Outcome>();
const requests: Json[] = [];

function send(res: ServerResponse, status: number, body: unknown) {
  res.writeHead(status, { "Content-Type": "application/json" });
  res.end(JSON.stringify(body));
}

function postmarkError(res: ServerResponse, status: number, code: number, message: string) {
  send(res, status, { ErrorCode: code, Message: message });
}

async function readBody(req: IncomingMessage): Promise<string> {
  const chunks: Buffer[] = [];
  for await (const chunk of req) chunks.push(chunk as Buffer);
  return Buffer.concat(chunks).toString("utf8");
}

function activated(id: string): Json {
  return {
    Message: "OK",
    Bounce: {
      ID: Number(id),
      Type: "HardBounce",
      TypeCode: 1,
      Inactive: false,
      CanActivate: true,
      MessageStream: "outbound",
    },
  };
}

function postmarkApi(req: IncomingMessage, res: ServerResponse, path: string) {
  const match = path.match(/^\/bounces\/(\d+)\/activate$/);
  if (!match || req.method !== "PUT") {
    return postmarkError(res, 404, 404, `Unrecognized request (${req.method}: ${path})`);
  }
  const id = match[1];
  requests.push({ method: req.method, path, id });
  if (!req.headers["x-postmark-server-token"]) {
    return postmarkError(res, 401, 10, "No Account or Server API tokens were supplied in the HTTP headers.");
  }
  const outcome = outcomes.get(id) ?? "agree";
  if (outcome === "unreachable") {
    req.socket.destroy();
    return;
  }
  if (outcome === "refuse") {
    return postmarkError(res, 422, 701, "This bounce cannot be activated.");
  }
  return send(res, 200, activated(id));
}

function control(res: ServerResponse, path: string, query: URLSearchParams, body: Json) {
  if (path === "/_stub/health") return send(res, 200, { ok: true });
  if (path === "/_stub/reactivation") {
    const id = String(body.id);
    const outcome = body.outcome as Outcome;
    if (!["agree", "refuse", "unreachable"].includes(outcome)) {
      return send(res, 400, { error: `unknown outcome ${outcome}` });
    }
    outcomes.set(id, outcome);
    return send(res, 200, { id, outcome });
  }
  if (path === "/_stub/requests") {
    const id = query.get("id");
    return send(res, 200, requests.filter((r) => !id || r.id === id));
  }
  return send(res, 404, { error: `unknown control ${path}` });
}

const server = createServer(async (req, res) => {
  const url = new URL(req.url ?? "/", PUBLIC_URL);
  const raw = await readBody(req);
  try {
    if (url.pathname.startsWith("/_stub/")) {
      return control(res, url.pathname, url.searchParams, raw ? JSON.parse(raw) : {});
    }
    return postmarkApi(req, res, url.pathname);
  } catch (error) {
    postmarkError(res, 500, 500, String(error));
  }
});

server.listen(PORT, "127.0.0.1");
