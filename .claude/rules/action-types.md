---
paths:
  - "src/action.rs"
  - "src/action/**"
  - "src/*/actions.rs"
  - "src/*/actions/**"
---

# Action inputs, outputs and problems

- Input structs derive `Deserialize` + `JsonSchema` with
  `#[serde(deny_unknown_fields)]` and `#[schemars(description = "…",
  length(..))]` on each field (attributes, not doc comments; limits from
  constants such as `MAX_NAME_LENGTH`). Choices are typed enums
  (`ApiScope`, `TokenLifetime`) with `#[serde(rename)]` values, so a bad
  value is rejected at the boundary (400 for a form, `invalid_json` for the
  API). The same struct is the POST route's `Form<…>`, the API body and the
  MCP arguments. Output structs derive `Serialize` + `JsonSchema` and are
  never a DB model; browser-only actions may hand the model back to the page
  (`change_password` returns the `User` to sign in again).
- Problems implement `ActionProblem` with one `spec()`:
  `ProblemSpec::new("snake_case_code", "Message.").on_field(FIELD)
  .with_status(StatusCode::X)` (code stable, field names the input, status
  default 422); wrapped problems return the inner `problem.spec()`.
  Shared problems are wrapped, never copied: `NameProblem`,
  `PasswordProblem`, `CurrentPasswordProblem` (from
  `check_current_password`, which also rate-limits and counts failures), and
  `TooManyAttempts`. Use `Infallible` when an action can't fail.
- Procedures return `Result<Result<T, FieldError>>`; `FieldError` is a
  `#[record]` (`field`, `message`) built with `FieldError::of(problem)`.
  HTML pages render `page_status(problem)` (200 for fixable problems, 429
  for rate limits); JSON keeps `problem.status()`.
