---
paths:
  - "src/deliverability.rs"
  - "src/deliverability/**"
  - "src/postmark.rs"
  - "src/config/postmark.rs"
  - "src/config/app_secret.rs"
  - "src/preferences/emails.rs"
  - "assets/js/dialog-link.js"
  - "src/preferences/unsubscribe.rs"
  - "src/preferences/actions/unsubscribe.rs"
  - "src/preferences/actions/unsubscribe/**"
  - "src/preferences/pages/unsubscribe_page.rs"
  - "e2e/support/postmark.ts"
  - "e2e/support/postmark-stub.ts"
---

# Email deliverability and one-click unsubscribe

- Spec: `specs/email-deliverability.md` (approved; change it first).
- `src/postmark.rs` (infrastructure): `PostmarkApi` (`POSTMARK_SERVER_TOKEN`;
  `POSTMARK_API_BASE`, https or loopback, defaults to the mailer's
  `POSTMARK_BASE_URL`, then Postmark's: both must be the same host; no
  token = Try again always fails) and `PostmarkWebhook`
  (`POSTMARK_WEBHOOK_USER` + `_PASSWORD`, both or neither; neither = 404).
  Credentials are compared as HMAC tags (constant time), never in `Debug`.
- `POST /webhooks/postmark` (`receive_postmark_report`) is the only way an
  account is marked: 401 for wrong or missing Basic credentials, 200 for
  anything readable, each report `ID` once (`postmark_reports`, 45 days).
  Only `HardBounce` and spam complaints for the current address mark (the
  insert re-checks `users.email`). Spam replaces a bounce, never the
  reverse; a later hard bounce only updates `bounce_id`, which Try again
  sends to `PUT /bounces/{id}/activate`. Events: `email_bouncing` /
  `email_reported_as_spam` (channel `postmark`), `email_reactivated` (Try
  again, or `follow_email_change` in `confirm_email_change`).
- The mark (`email_deliverability`) is read as `EmailDelivery` (`Ok` /
  `Bouncing` / `ReportedAsSpam`). Optional emails check
  `preferences::notifications::sends`; everything else ignores the mark.
- The notice (`pages/delivery_notice.rs`) tops every account page (not
  admin). Try again is a plain POST (`/account/email-delivery/reactivate`,
  hidden `from` matched against `AccountPage::ALL`), 3 per hour per
  account; success sets `Flash::EmailReactivated`, failure redisplays with
  `ReactivationFailed`. The notice owns the wording ("We'll send to
  <address> again." and the failure sentence): a flash can't carry the
  address, so its `message()` is only a fallback. Change email links to
  `change_email_link()` (`/account#change-email`); `dialog-link.js` on
  Profile opens the dialog the hash names (on load and `hashchange`, then
  drops the hash), because a `<dialog>` opens only through `showModal()`,
  never a fragment or `:target`, and a link from another page can't use
  `command="show-modal"`.
- Unsubscribe links (`preferences/unsubscribe.rs`):
  `/unsubscribe/<usr_…>.<topic slug>.<base64url HMAC-SHA256>` keyed by
  `APP_SECRET` (required, at least 32 bytes, never in `Debug`), checked
  with `verify_slice` before the account is looked up. They never expire
  (rotating `APP_SECRET` breaks every link sent); the request log hides
  them. GET only asks; POST (origin check off, the signature is the
  authority) takes `choice=on`, anything else (a mail client's
  `List-Unsubscribe=One-Click`) turns the topic off, and answers 200. A
  real change records `notifications_updated` (channel `email_link`);
  turning off also emails "Sign-in alerts were turned off" (20/hour).
- `Email.headers` go to Postmark's `Headers` and the file mailer's JSON;
  sign-in alerts carry `List-Unsubscribe` and `List-Unsubscribe-Post`.
- e2e: `support/postmark-stub.ts` (e2e port + 2000) answers
  `/bounces/{id}/activate`; `postmark.reactivation(id, …)` picks the answer.
