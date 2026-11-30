---
paths:
  - "src/terms.rs"
  - "src/terms/**"
  - "src/layout/footer.rs"
  - "src/auth/pages/register.rs"
  - "assets/css/pages/terms.css"
---

# Terms and privacy

- Spec: `specs/terms-and-privacy.md` (approved; change it first).
- One version covers both pages: `CURRENT_TERMS` (`terms/version.rs`, a
  date). Publishing new terms is a code change: edit
  `terms/text/terms.md` / `privacy.md` (blank-line paragraphs, `## `
  headings), set the new date and add it to `TermsVersion::parse`'s known
  list. `/terms` and `/privacy` (`terms_pages.rs`) show it as "Last
  updated <Month D, YYYY>"; the footer links both on every page.
- `terms_records` (one row per account and version, `UNIQUE`): `agreed`
  only from a registration (`RegistrationJob.terms`, the version and time
  taken when the form was posted; an unknown version or an old job without
  it records nothing), `shown` from opening either page signed in or
  pressing Dismiss (`note_terms_shown`, `Permission::AcknowledgeTerms`,
  browser-only). Inserts are `ON CONFLICT DO NOTHING` and the event
  (`terms_agreed` / `terms_shown`, `{"version"}`) is written only when a
  row was, so nothing is recorded twice and `shown` never replaces
  `agreed`. No API, MCP tool or form field can name a version.
- The notice (`terms_toast`, rendered by `account_shell`, so only on
  `/account` pages) is a `toaster(persistent: true)`: no auto-hide, closed
  only by its own buttons. It shows to accounts with no row for
  `CURRENT_TERMS`, unless the page already opened a toast (`flash_toast` /
  `page_toast` call `web::mark_toast_open`; the notice checks
  `toast_is_open` and waits for the next page). It never blocks anything. Dismiss is a plain form POST to `/account/terms/dismiss` that
  returns to `return_to` through `safe_return_path`.
- Read-only views: the admin user page's "Terms and privacy" card
  (`terms_line`), `terms.csv` in the data export. Support: `webserver
  admin clear-terms <email>` (`clear_terms`) deletes the rows and prints
  what it removed; the e2e seed gives every seeded user a current
  agreement (`seed_current_agreement`), so they see no notice.
