import type { APIRequestContext } from "@playwright/test";
import { e2ePort } from "./environment";

export const POSTMARK_WEBHOOK_USER = "postmark-e2e";
export const POSTMARK_WEBHOOK_PASSWORD = "postmark-e2e-webhook-password";

export type PostmarkReport = "HardBounce" | "SoftBounce" | "SpamComplaint";
export type Reactivation = "agree" | "refuse" | "unreachable";
export type Credentials = { user: string; password: string } | null;

const TYPE_CODES: Record<PostmarkReport, number> = {
  HardBounce: 1,
  SoftBounce: 4096,
  SpamComplaint: 512,
};

let lastId = 0;

export function postmarkStubPort(): number {
  return e2ePort() + 2000;
}

export function postmarkApiBase(): string {
  return `http://127.0.0.1:${postmarkStubPort()}`;
}

export function newBounceId(): number {
  lastId = Math.max(Date.now() * 1000 + Math.floor(Math.random() * 1000), lastId + 1);
  return lastId;
}

export function postmarkReport(email: string, type: PostmarkReport, id = newBounceId()) {
  return {
    RecordType: type === "SpamComplaint" ? "SpamComplaint" : "Bounce",
    Type: type,
    TypeCode: TYPE_CODES[type],
    ID: id,
    Email: email,
    BouncedAt: new Date().toISOString(),
    MessageStream: "outbound",
    Inactive: type !== "SoftBounce",
    CanActivate: type !== "SpamComplaint",
  };
}

function basicAuth(credentials: { user: string; password: string }): string {
  return `Basic ${Buffer.from(`${credentials.user}:${credentials.password}`).toString("base64")}`;
}

export async function postToPostmarkWebhook(
  request: APIRequestContext,
  report: Record<string, unknown>,
  credentials: Credentials = { user: POSTMARK_WEBHOOK_USER, password: POSTMARK_WEBHOOK_PASSWORD },
): Promise<number> {
  const headers: Record<string, string> = { "Content-Type": "application/json" };
  if (credentials) headers.Authorization = basicAuth(credentials);
  const response = await request.post("/webhooks/postmark", {
    headers,
    data: JSON.stringify(report),
    maxRedirects: 0,
  });
  return response.status();
}

async function control<T>(path: string, body?: Record<string, unknown>): Promise<T> {
  const response = await fetch(`${postmarkApiBase()}/_stub/${path}`, {
    method: body ? "POST" : "GET",
    headers: { "Content-Type": "application/json" },
    body: body ? JSON.stringify(body) : undefined,
  });
  if (!response.ok) throw new Error(`Postmark stub ${path}: ${await response.text()}`);
  return response.json() as Promise<T>;
}

export const postmark = {
  reactivation(id: number, outcome: Reactivation) {
    return control<{ id: string; outcome: Reactivation }>("reactivation", { id, outcome });
  },
  requests(id: number) {
    return control<{ method: string; path: string; id: string }[]>(`requests?id=${id}`);
  },
};
