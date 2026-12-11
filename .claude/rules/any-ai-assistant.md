---
paths:
  - "src/oauth/client.rs"
  - "src/oauth/client_metadata.rs"
  - "src/oauth/redirect.rs"
  - "src/oauth/authorize.rs"
  - "src/oauth/grant.rs"
  - "src/oauth/routes.rs"
  - "src/server/mcp_client_tests.rs"
  - "src/server/mcp_client_tests/**"
  - "src/pages/ai_assistants.rs"
  - "src/pages/ai_assistants/**"
  - "src/pages/skill_md.rs"
  - "docs/mcp-clients.md"
  - "docs/mcp-clients/**"
---

# Any AI assistant (standards, not client names)

- Spec: `specs/use-from-any-ai-assistant.md` (approved; change it first).
- No code path depends on which client connects. Known clients exist only
  as profiles (`docs/mcp-clients/*.json`, replayed by
  `server/mcp_client_tests.rs`) and in the table in `docs/mcp-clients.md`.
- Registration (`oauth/client_metadata.rs`, DCR and metadata documents
  alike): a client is public when `"none"` is its
  `token_endpoint_auth_method`, is in
  `token_endpoint_auth_methods_supported`, or neither is given; only
  secrets or signed JWTs are refused. Its grant and response types are
  ignored: it only ever gets the code flow and refresh tokens.
- `/oauth/authorize` checks the client and redirect URI first (else the
  400 "Can't connect this app" page, never a redirect), then
  `response_type=code`, PKCE `S256` and `resource` (else an error redirect).
- Redirects (`redirect::matches_registered`): exact, except a registered
  `http` loopback URI (`127.0.0.1`, `[::1]`, `localhost`) matches on any
  port. The request stores the URI as requested (with its port), so the
  exchange repeats it.
- `resource` is optional on `/oauth/authorize` and `/oauth/token`
  (`authorize::is_this_resource`): absent means this app's MCP URL; any
  other value is still refused.
- `offline_access` is in the authorization server's `scopes_supported`
  only, accepted and ignored (never on the approval screen; refresh tokens
  are always issued).
- `/docs/ai-assistants` (`routes::AI_ASSISTANTS_PATH`; steps per client in
  `pages/ai_assistants/assistants.rs`) and `/SKILL.md` (`pages/skill_md.rs`,
  generated from the tool registry, `text/markdown`) are public, sent
  `public, max-age=3600` (the docs page adds `Vary: Cookie` for its theme;
  `inject_globals` makes both `no-store` for a signed-in user), and never
  mention tokens. The Connected apps card and the "Can't connect this app"
  page link to the docs page.
