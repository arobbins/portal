---
status: approved
capability: Use the app from any AI assistant
---

# Use the app from any AI assistant

## Goal
We bet that people will run our software through their own AI agent. Whatever
assistant they use (ChatGPT, Claude, a coding agent, and later Gemini and Copilot),
it should connect to their account and use every tool without help from us. We get
there by following the standards, never by writing code for one client, and we prove
each client works with recorded profiles, the official conformance suite and dated
live checks. Adding a client means adding its profile and checking it live once.

## Behaviour
- R1 Any MCP client that follows the standards can connect; none is blocked or treated
  specially by name. No code path depends on which client is connecting: known clients
  exist only as recorded profiles (R9) and in the client table (R11).
- R2 A client registers (by Client ID Metadata Document or `POST /oauth/register`) when
  `"none"` is its `token_endpoint_auth_method` or is listed in its
  `token_endpoint_auth_methods_supported`, even if it prefers another method. Grant and
  response types the app doesn't offer are ignored; only `authorization_code` and
  `refresh_token` are ever issued, and the client is treated as public (no secret is
  checked). A client offering only secrets or signed JWTs is still refused, as today.
  Server-tested with ChatGPT's published document.
- R3 A registered `http` redirect URI on a loopback host (`127.0.0.1`, `[::1]`,
  `localhost`) matches that URI on any port: `http://localhost/callback` accepts
  `http://localhost:53124/callback`. Scheme, host, path and query still match exactly;
  every other redirect URI matches exactly as today.
- R4 An authorization or token request without `resource` is treated as asking for this
  app's MCP URL. A `resource` naming anything else is still refused, as today.
- R5 `offline_access` is listed in the authorization server's `scopes_supported` and
  accepted when asked for. It's never shown on the approval screen and changes nothing:
  refresh tokens are always issued.
- R6 `/mcp` serves both protocol eras on the one endpoint:
  - A client that starts with `initialize` gets `2025-11-25`, `2025-06-18` or
    `2025-03-26`, whichever it asks for, and `2025-11-25` for anything else.
  - A `2026-07-28` client sends no `initialize`: each request carries the
    `MCP-Protocol-Version: 2026-07-28` and `Mcp-Method` headers (`Mcp-Name` too for
    `tools/call`), the version in `params._meta["io.modelcontextprotocol/protocolVersion"]`
    and its capabilities in `params._meta["io.modelcontextprotocol/clientCapabilities"]`
    (an object, `{}` when it has none).
    The server answers `server/discover`, `tools/list` and `tools/call`; every result
    has the field `resultType: "complete"`; `server/discover` has the fields
    `cacheScope: "public"` and `ttlMs: 3600000`, and `tools/list` has
    `cacheScope: "private"` (it depends on the token) and `ttlMs: 300000`.
  - Checked in this order: a missing or mismatched `Mcp-Method` or `Mcp-Name` gets HTTP
    400 with JSON-RPC error `-32020`; then a missing `_meta`, a missing `_meta` version, or
    a missing or non-object `clientCapabilities` gets 400 with `-32602`; then a header version that differs from
    the `_meta` one gets 400 with `-32020`; then an unsupported version gets 400 with `-32022` and
    `error.data.supported` listing the supported versions; an unknown method gets 404
    with `-32601`. A request without `MCP-Protocol-Version` is served as today.
  - A request whose `Origin` header names another site gets 403; requests without
    `Origin` (assistants' servers) or from this app's own origin are served.
  Sign-in (401 with `resource_metadata`) and tool errors work the same in both eras.
- R7 Every tool has a `title` (its summary, e.g. "Get your profile") and the annotations
  `readOnlyHint`, `destructiveHint`, `idempotentHint` and `openWorldHint`, derived from
  what its action does:
  - reads (`get_profile`, `get_newsletters`, `get_billing`, `list_plans`): read-only,
    not destructive, idempotent;
  - setting values (`update_profile`, `update_newsletters`): not read-only, not
    destructive, idempotent;
  - `send_feedback` and `start_checkout`: not read-only, not destructive, not
    idempotent;
  - `openWorldHint` is false for all.
  An action can't be registered as a tool without declaring what it does
  (server-tested).
- R8 Tool schemas are self-contained: no `$ref` or `$defs` anywhere in `tools/list`.
  Tool names are at most 64 characters of `a-z`, `0-9` and `_`. Every structured
  result is also returned as JSON text, as today. Server-tested over every tool.
- R9 Each supported client has a recorded profile: how it registers (its metadata
  document or its registration request), its redirect URIs, whether it sends
  `resource`, the scopes it asks for and the protocol version it sends, taken from its
  official docs and confirmed at a live check. On every push a server test replays each
  profile through registration, authorization, code exchange, refresh, `initialize`,
  `tools/list` and one tool call. First version: Claude (claude.ai and Desktop),
  ChatGPT, Claude Code, Codex, Cursor and VS Code.
- R10 The official MCP conformance suite runs against the server in CI for the protocol
  versions in R6. Known failures are listed in a committed baseline; any new failure
  fails CI.
- R11 A client table (`docs/mcp-clients.md`) lists every client with its status
  ("Checked live on <date>", "Profile only" or "Not supported: <why>"), where its
  profile came from, and how to run a live check through a public tunnel. Claude and
  ChatGPT are checked live before this ships (ChatGPT: see Open questions). Listed as
  not supported in this version: Gemini Enterprise, Copilot Studio and Microsoft 365
  Copilot (they need a client secret), and the consumer Gemini app.
- R12 A public page `/docs/ai-assistants`, with the level-1 heading "Connect an AI
  assistant", shows:
  - the MCP address (`<origin>/mcp`) as text, with a **Copy address** button;
  - "Connecting by signing in needs the Pro plan.";
  - a section with a level-2 heading for each of "Claude", "ChatGPT", "Claude Code",
    "Codex", "Cursor" and "VS Code", with the steps to add the address and sign in;
  - "Other assistants" (level 2): any assistant that connects to remote MCP servers
    with sign-in works, or the person can tell their agent "Read <origin>/SKILL.md and
    set up Webserver", with a link "SKILL.md" to `/SKILL.md`.
  The API reference links to it as "Connect an AI assistant", and `/llms.txt` lists it.
- R13 The Developer tab's Connected apps card shows "MCP address" with the address as
  text, a
  **Copy address** button and a link "How do I connect an assistant?" to `/docs/ai-assistants`.
- R14 `/SKILL.md` (Agent Skills format, `text/markdown`) is generated from the same
  registry as `tools/list`, so a new tool appears in it without editing it. It has:
  - frontmatter `name: webserver` (the site's name in lowercase) and a `description`
    of what the app does that ends "This file sets Webserver up.";
  - how to connect: add `<origin>/mcp` as a remote MCP server and sign in in the
    browser, with a link to `/docs/ai-assistants`, and that it needs the Pro plan;
  - every tool by name with its summary and whether it reads or changes something;
  - "Ask the person before using a tool that changes something or starts a payment.
    Tools that only read need no confirmation.";
  - that errors carry a `code` and a `detail` saying how to fix the call, and that
    `send_feedback` reports a problem with the tools.
  It never mentions API tokens.
- R15 The "Can't connect this app" page links to `/docs/ai-assistants` ("See which
  assistants work and how to connect them").
- R16 What only the person can do, signed in in their browser, is listed with a link to
  its account card in the MCP `instructions` (both eras) and in `/SKILL.md` under "In the
  browser", so an assistant asked for one sends the person there: change the email
  address or the password, add or remove passkeys, turn two-factor on or off, see or
  sign out devices, see recent activity, see or disconnect connected apps, delete the
  account, export the data, change the payment method or cancel the plan. Every
  browser-only permission has a task except confirming identity, connecting an app,
  administering users, agreeing to the Terms and API tokens (R14). Server-tested
  (`mcp/tests.rs`, `server/skill_tests.rs`, `server/tools.rs`).

## Placement
- `/docs/ai-assistants` (public docs page, next to the API reference), `/SKILL.md`, the
  Developer tab's Connected apps card, the "Can't connect this app" page.
- MCP and its sign-in only; the JSON API is unchanged.
- `docs/mcp-clients.md` in the repository (not served).

## Security and abuse
- Accepting more clients doesn't widen what a token can do: PKCE `S256`, single-use
  codes, audience-bound tokens and refresh rotation with reuse detection all stay
  (connect-an-ai-assistant R4, R9).
- Loopback redirects on any port follow the OAuth standard for native apps; a program
  catching a code on another port can't use it without the PKCE verifier.
- Defaulting `resource` only ever means this app's MCP URL, the one resource it has.
- `/SKILL.md` and the docs page are public, hold no personal data, and never tell an
  agent to create, share or paste a token. They may be cached for an hour.
- Account events, emails and approvals are unchanged.

## Not in this version
Client IDs and secrets an account owner creates (Gemini Enterprise, Copilot Studio,
Microsoft 365 Copilot); `subscriptions/listen` and input-required results from MCP
2026-07-28 (tools need neither); asking for more scopes mid-session (403 `insufficient_scope` step-up); the
consumer Gemini app; non-rotating refresh tokens for Google's partner program; Copilot
Studio's other schema limits (enums, type arrays); API tokens in `/SKILL.md`; verified
or featured apps.

## Open questions
- ChatGPT's live check: OpenAI documents custom MCP servers only for Pro (read tools) and
  Business, Enterprise and Edu. Default: try on the Free plan; if it isn't offered,
  ChatGPT is "Profile only" in the client table until it's checked on a plan that allows it.
- Hosted Claude's metadata document URL isn't published. Default: its profile uses
  registration by `POST /oauth/register`, which it falls back to.

## Scenarios
Accounts that connect are on Pro (plan-entitlements R4).
- S1 Given a signed-out visitor, when they open `/docs/ai-assistants`, then it's headed
  "Connect an AI assistant", shows `<origin>/mcp`, "Connecting by signing in needs the
  Pro plan.", the sections Claude, ChatGPT, Claude Code, Codex, Cursor, VS Code and Other
  assistants, and a link to `/SKILL.md`; the API reference links to it. (covers R12)
- S2 Given a signed-in Pro account, when it opens the Developer tab, then the Connected
  apps card shows "MCP address" with `<origin>/mcp`, a Copy address button and a link
  "How do I connect an assistant?" that opens `/docs/ai-assistants`. (covers R13)
- S3 Given anyone, when they fetch `/SKILL.md`, then it's `text/markdown`, starts with
  frontmatter naming `webserver`, gives `<origin>/mcp`, names every tool that a
  full-scope `tools/list` returns, says to ask the person before tools that change
  something, and doesn't contain "token". (covers R14)
- S4 Given a client that registers `http://127.0.0.1/callback` through
  `/oauth/register` with `token_endpoint_auth_methods_supported` of `["none",
  "private_key_jwt"]` and an extra grant type, when it starts authorization with
  `redirect_uri` `http://127.0.0.1:<port>/callback`, no `resource` and scope
  `profile:read offline_access`, then the approval screen lists only "Read your profile
  (profile:read)"; after Allow access the code arrives on that port, the exchange
  without `resource` returns an access and a refresh token, and `get_profile` works.
  (covers R2, R3, R4, R5)
- S5 Given a client asking for `resource` `https://elsewhere.test/mcp`, then
  authorization is refused as today. (covers R4)
- S6 Given any client, when it sends `initialize` asking for `2025-11-25`, then it gets
  `2025-11-25`; asking for `2030-01-01`, it gets `2025-11-25`. (covers R6)
- S9 Given a `2026-07-28` client with no `initialize`, when it sends `server/discover`
  and then `tools/list` with the required headers, then both answer with
  `resultType: "complete"` and the `cacheScope` and `ttlMs` R6 lists, and `tools/list`
  without a token shows only `list_plans`; a `tools/call` for `get_profile` without a
  token gets 401 with `resource_metadata`; an `Mcp-Method` header that doesn't match the
  body gets 400 with `-32020`; `MCP-Protocol-Version: 2030-01-01` gets 400 with
  `-32022` listing `2026-07-28`; a request with `Origin: https://elsewhere.test`
  gets 403; a request without `clientCapabilities` in its `_meta` gets 400 with
  `-32602`. (covers R6)
- S7 Given a full-scope MCP token, when the client calls `tools/list`, then every tool
  has a `title` and the four annotations as R7 lists them, no `$ref` or `$defs` appears
  anywhere in the response, and every name matches `^[a-z0-9_]{1,64}$`. (covers R7, R8)
- S8 Given a client using a redirect URI it didn't register, when the "Can't connect
  this app" page shows, then it links to `/docs/ai-assistants`. (covers R15)
- R1, R9 and R10 are server-tested or CI; R11 is checked by the reviewer.

## Changes
- 2026-12-09: R13's link reads "How do I connect an assistant?" (it was "How to
  connect an assistant"), and the card's intro is reworded (user's decision).
- 2026-12-09: a server error while checking the token is also `-32603` with
  `error.data.request_id` (it was the API's problem JSON), and a client's own
  `x-request-id` is kept only when it's a UUID, so the id an error names is always one
  `send_feedback` accepts; server-tested.
- 2026-12-09: a tool error carries the call's `request_id` (a server error, in
  `error.data`), and the instructions say to quote it with `send_feedback`, since MCP
  agents can't see response headers (fbk_pdsa2xs5LnUHzZFkQ1i5); a contained change made
  directly, server-tested.
- 2026-12-08: R16, links for what only the person can do in the browser (user's
  decision after reviewing "users want their agent with your stuff"); a contained
  change made directly, server-tested.
- 2026-12-07: approved the `clientCapabilities` amendment.
- 2026-12-07: 2026-07-28 requests must carry `clientCapabilities`; a missing `_meta`,
  version or capabilities gets `-32602` (user's decision, after the conformance suite).
- 2026-12-07: approved.
- 2026-12-07: MCP 2026-07-28 served alongside the older versions (user's decision).
- 2026-12-07: drafted; read-tool hints, headings and link wording filled in after the
  scenario writer's report.
