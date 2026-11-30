---
paths:
  - "src/mcp.rs"
  - "src/mcp/**"
  - "src/server/tools.rs"
  - "e2e/tests/api-mcp.spec.ts"
---

# MCP endpoint

`src/mcp.rs` (auth and dispatch) + `src/mcp/rpc.rs` (JSON-RPC responses, `RpcError`), `POST /mcp`:

- Streamable HTTP, stateless JSON-RPC 2.0 (`initialize`, `ping`,
  `tools/list`, `tools/call`; any object without an `id` is a notification
  and gets 202, whatever else it holds). Every registered
  `ApiAction` is a tool named after its id (`get_profile`), with its request
  schema as `inputSchema` and response schema as `outputSchema`.
- Only tokens issued for `TokenAudience::Mcp` ("Used by: AI assistants" on
  the Developer tab) and sign-in tokens from connected apps
  (`connected-apps.md`) work here, and they don't work on `/api/v1`.
  `tools/list` shows only the tools the token's permissions allow; without
  a token only public tools (`public_tool`), and other calls get 401 with
  `resource_metadata`. A paused app (`Denied::UpgradeRequired`) still lists
  its tools; calling one is an `upgrade_required` tool error.
- Tool problems are results with `isError: true` and the problem+json body
  as text (so the model can read `code` and `detail`); bad arguments and
  unknown tools are JSON-RPC `-32602` errors. A server error (a tool's
  outer `Err`, reading the body) is logged and answered with `-32603` and a
  generic message, status 500 like `/api/v1`'s `internal_error`
  (`internal_error` in `rpc.rs`), never Topcoat's HTML error page.
