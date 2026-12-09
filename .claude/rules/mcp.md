---
paths:
  - "src/mcp.rs"
  - "src/mcp/**"
  - "src/server/tools.rs"
  - "src/server/mcp_tests.rs"
  - "e2e/tests/api-mcp.spec.ts"
  - "e2e/tests/mcp-conformance.spec.ts"
  - "e2e/conformance/**"
---

# MCP endpoint

`src/mcp.rs` (route, auth, era dispatch), `mcp/legacy.rs`, `mcp/modern.rs`,
`mcp/tools.rs` (tool list and calls), `mcp/schema.rs`, `mcp/version.rs`,
`mcp/rpc.rs` (JSON-RPC responses, `RpcError`), `POST /mcp`:

- Streamable HTTP, stateless JSON-RPC 2.0; any object without an `id` is a
  notification and gets 202. An `Origin` that isn't `APP_BASE_URL`'s origin
  gets 403 (DNS rebinding); no `Origin` (assistants' servers) is served.
- **Two eras on one endpoint**, chosen by the `MCP-Protocol-Version` header:
  absent or a legacy version → `legacy.rs` (`initialize` negotiates
  `LEGACY_VERSIONS`, newest for anything unknown; `ping`, `tools/list`,
  `tools/call`). `2026-07-28` (or anything newer) → `modern.rs`, checked in
  order: `Mcp-Method` / `Mcp-Name` (`=?base64?…?=` decoded) equal the body,
  else 400 `-32020`; `_meta`, its protocol version or an object
  `clientCapabilities` missing → 400 `-32602`; version different from
  the header → 400 `-32020`; unsupported → 400 `-32022`
  with `data.supported`; then `server/discover`, `tools/list`, `tools/call`
  only (else 404 `-32601`). Modern results carry `resultType: "complete"`;
  discover and the tool list carry `cacheScope` / `ttlMs`.
- Every registered `ApiAction` is a tool named after its id
  (`get_profile`, at most 64 `a-z0-9_`), `title` = its summary,
  annotations from its required `const EFFECT: Effect` (`Reads`, `Sets`,
  `Creates`; the first tool that deletes adds `Deletes` with
  `destructiveHint: true`; never open-world), and self-contained schemas
  (`schema::self_contained` inlines `$ref`, drops `$defs`; MCP only).
- `instructions` (in `initialize` and `server/discover`) end with the
  browser tasks (`api/browser_task.rs`, `in_the_browser`): what only the
  person can do, each with its account card's link; `/SKILL.md` has the
  same list under "In the browser".
- Only tokens issued for `TokenAudience::Mcp` and sign-in tokens from
  connected apps work here. `tools/list` shows only what the token's
  permissions allow; without a token only public tools, and other calls get
  401 with `resource_metadata` (both eras). A paused app still lists its
  tools; calling one is an `upgrade_required` tool error.
- Tool problems are results with `isError: true` and the problem+json body
  as text, plus the call's `request_id` (`env.request_id`, the
  `x-request-id`), so agents can cite it in `send_feedback`; every
  structured result is also JSON text. Bad arguments and
  unknown tools are `-32602`. A server error is logged and answered `-32603`
  with a generic message and `data.request_id`, status 500, never Topcoat's
  HTML error page.
- Conformance: `e2e/tests/mcp-conformance.spec.ts` runs the official suite
  per version against `e2e/conformance/<version>.yaml` baselines; see
  `docs/mcp-clients.md`.
