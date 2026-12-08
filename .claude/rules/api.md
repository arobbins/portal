---
paths:
  - "src/action.rs"
  - "src/action/**"
  - "src/*/actions.rs"
  - "src/*/actions/**"
  - "src/permission.rs"
---

# Actions

The app is AI-native: every feature is one **action** that the page, the
JSON API and the MCP endpoint all call, so permission checks can't be
skipped by any path. New features follow the `new-action` skill.

- Signed-in actions: `async fn verb_thing(env: &Env<'_>, caller: &Caller, input: &Input)
  -> ActionResult<Output, Problem>` (`Result<Result<Output,
  ActionError<Problem>>>`: outer = server error, inner = denied or a user
  problem). Sync actions without I/O drop `env` and the outer `Result`.
  Actions never take `cx` or the session (passkey ceremony actions take
  `&Session` for ceremony state only); pages pass `&env(cx)`.
- Public actions (before sign-in: `sign_in_with_password`, `register`,
  `request_password_reset`, `set_password_from_link`, passkey sign-in) take no
  `Caller` and return `Outcome<Output, Problem>`; they rate-limit themselves.
- **Authorization lives in the action**, first thing:
  `authorize!(caller.require(Permission::X))` (`src/permission.rs`). A
  `Permission` is checked twice: the caller's workspace role must grant it
  (`WorkspaceRole::Owner` grants everything today), and a token caller also
  needs what the permission's `token_access()` says: `Scope(s)` (with
  `implies`), `AnyToken` (sending API feedback) or `BrowserOnly`, which
  every security-sensitive permission is (password, email, passkeys, API
  tokens, account deletion, administering users). Paid-only: `plan-entitlements.md`. Add a permission
  for every new capability; never check scopes directly. Return problems
  with `return fail(Problem::X)`.
- Owned rows are scoped by `caller.owner_id()` (teams later: `tenancy.md`).
- Lists a page shows come from actions too (`list_passkeys`,
  `list_api_tokens`), so an API or MCP tool can expose them later.
- Pages build callers with `browser_caller(cx)` (procedures; `None` → return
  `FieldError::session_expired()`) or `require_browser_caller(cx)?` (POST
  routes; redirects to sign-in). `authenticate(cx, audience)` (→ `authenticate_header(env, header, audience)`) builds
  `Caller::api_token(..)` for the API. Pages turn errors into their problem
  with `error.for_browser()?` (a browser caller is never denied); an `Infallible`
  action's result is `.await?.for_page()?` (`ForPage`).
- Inputs, outputs, problems and procedure errors: `action-types.md`.
- Every write records an account event: `account-events.md`. Ids: `public-ids.md`.
