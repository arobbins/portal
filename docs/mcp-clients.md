# MCP clients

Which AI assistants connect to `/mcp` by signing in, how we know, and how to
check one live. Spec: `specs/use-from-any-ai-assistant.md` (R9, R11). No code
depends on which client connects: a client is supported when it follows the
standards, and each one listed here has a recorded profile that
`src/server/mcp_client_tests.rs` replays on every push (register, authorize,
exchange, refresh, `initialize`, `tools/list`, one tool call).

## Clients

| Client | Status | Registers by | Profile | Profile source (recorded 2026-12-07) | Not yet confirmed |
| --- | --- | --- | --- | --- | --- |
| Claude (claude.ai and Desktop) | Profile only (check live before this ships) | `POST /oauth/register` | [claude.json](mcp-clients/claude.json) | Anthropic's remote MCP connector docs; its metadata document URL isn't published, so it uses the registration it falls back to | protocol version |
| ChatGPT | Profile only (check live before this ships; see the spec's open question on plans) | Client ID Metadata Document `https://chatgpt.com/oauth/client.json` | [chatgpt.json](mcp-clients/chatgpt.json) | The published metadata document (verbatim) and OpenAI's custom connector docs | scopes, `offline_access`, protocol version |
| Claude Code | Profile only | Client ID Metadata Document `https://claude.ai/oauth/claude-code-client-metadata` | [claude-code.json](mcp-clients/claude-code.json) | Claude Code MCP docs | client name, `resource`, scopes, `offline_access`, protocol version |
| Codex | Checked live on 2026-12-07 | Client ID Metadata Document `https://chatgpt.com/oauth/codex/client.json` | [codex.json](mcp-clients/codex.json) | Codex CLI MCP docs; the live check (Codex app, `http://localhost:3000/mcp`: sign-in, profile and billing reads, a profile update logged as `profile_updated` by "Codex (127.0.0.1)") fetched the same document | `resource` (recorded as not sent), scopes, `offline_access`, protocol version |
| Cursor (desktop) | Profile only | `POST /oauth/register`, redirect `http://localhost:8787/callback` | [cursor.json](mcp-clients/cursor.json) | Cursor MCP docs | client name, `resource`, scopes, `offline_access`, protocol version |
| Cursor (cloud agents) | Profile only | `POST /oauth/register`, redirect `https://www.cursor.com/agents/mcp/oauth/callback` | [cursor-cloud.json](mcp-clients/cursor-cloud.json) | Cursor MCP docs | client name, `resource`, scopes, `offline_access`, protocol version |
| VS Code | Profile only | Client ID Metadata Document `https://vscode.dev/oauth/client-metadata.json` | [vscode.json](mcp-clients/vscode.json) | VS Code MCP docs | client name, scopes, `offline_access` |
| Gemini Enterprise | Not supported: needs a client ID and secret the account owner creates | | | | |
| Copilot Studio | Not supported: needs a client ID and secret the account owner creates | | | | |
| Microsoft 365 Copilot | Not supported: needs a client ID and secret the account owner creates | | | | |
| Gemini app (consumer) | Not supported: left out of this version (see the spec's "Not in this version") | | | | |

Status is one of "Checked live on <date>", "Profile only" or "Not supported:
<why>". A live check replaces "Profile only" with the date and fixes the
profile's `unconfirmed` fields from what the client really sent (the server
log and the `oauth_clients` row show it).

## Profiles

`docs/mcp-clients/<client>.json`: `registration` (`dynamic` with the
`POST /oauth/register` body, or `metadata_document` with the document the
client publishes), `redirect_uri` (the one it sends to `/oauth/authorize`,
loopback ports included), `sends_resource`, `scopes`
(`protected_resource_metadata`: what our metadata lists), `adds_offline_access`,
`protocol_version`, `source`, `recorded` and `unconfirmed`. Profiles never
need the network: metadata documents are stored in the profile, not fetched.

Adding a client: write its profile from its official docs, add it to
`PROFILES` in `src/server/mcp_client_tests.rs`, add a row here as "Profile
only", and check it live once.

## Live check

Passkeys are tied to `localhost`, so sign in with a password.

1. Start a tunnel: `ngrok http 3000`, and note its `https://…` address.
2. Stop `topcoat dev` and start it again with `LOCAL_TUNNEL=1
   APP_BASE_URL=<ngrok address> topcoat dev` (the address must be the app's
   own origin, or the OAuth metadata and redirects point at localhost).
   `LOCAL_TUNNEL=1` lets this https address keep log mail, relaxed rate
   limits and the `TOPCOAT_DEV_URL` that `topcoat dev` sets, which startup
   otherwise refuses away from `localhost`; startup warns while it's on.
   Never set it anywhere else.
3. Sign in at `<ngrok address>/login` with an account on the Pro plan.
4. In the client, add `<ngrok address>/mcp` as a remote MCP server (steps per
   client on `/docs/ai-assistants`), sign in, choose Allow access, and ask it
   to call `get_profile`.
5. Watch `scripts/tail-events.sh` for `app_connected` and the tool call,
   update the profile's `unconfirmed` fields and this table's status.
6. Stop ngrok, and restart `topcoat dev` without the `LOCAL_TUNNEL` and
   `APP_BASE_URL` overrides.

## Conformance

`e2e/tests/mcp-conformance.spec.ts` runs `@modelcontextprotocol/conformance`
(pinned in `e2e/package.json`) against the e2e server for `2025-03-26`,
`2025-06-18`, `2025-11-25` and `2026-07-28` with `--suite all`. Known
failures are in `e2e/conformance/<version>.yaml`; a new failure, or a listed
one that starts passing, fails the run. Rewrite a baseline only for a reason
you can name (a new suite version, a feature added).
