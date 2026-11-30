---
paths:
  - "src/deliverability.rs"
  - "src/deliverability/**"
  - "src/postmark.rs"
  - "src/preferences/unsubscribe.rs"
  - "src/preferences/actions/unsubscribe.rs"
  - "src/preferences/actions/unsubscribe/**"
  - "src/preferences/pages/unsubscribe_page.rs"
  - "e2e/support/postmark.ts"
  - "e2e/support/postmark-stub.ts"
---

# Email deliverability and one-click unsubscribe

- Spec: `specs/email-deliverability.md` (approved; change it first).
- `src/postmark.rs` is infrastructure: `PostmarkApi` (`POSTMARK_SERVER_TOKEN`
  + `POSTMARK_API_BASE`, https or loopback; `None` without a token, so Try
  again then always fails) and `PostmarkWebhook` (`POSTMARK_WEBHOOK_USER` +
  `POSTMARK_WEBHOOK_PASSWORD`, both or neither; neither = the webhook
  answers 404). Credentials are compared as HMAC tags (constant time) and
  never shown by `Debug`.
- `POST /webhooks/postmark` (`receive_postmark_report`) is the only way an
  account is marked. 401 for wrong or missing Basic credentials; 200 for
  anything readable. Each report `ID` is handled once (`postmark_reports`,
  cleanup after 45 days). Only `HardBounce` and spam complaints mark, and
  only for the account's current address (the insert re-checks
  `users.email`). A spam complaint replaces a bounce, never the reverse; a
  later hard bounce only updates the stored `bounce_id`, which Try again
  sends to `PUT /bounces/{id}/activate`. Events: `email_bouncing` /
  `email_reported_as_spam` (channel `postmark`), `email_reactivated` (Try
  again, or `follow_email_change` inside `confirm_email_change`).
- The mark (`email_deliverability`, one row per account) is read as
  `EmailDelivery` (`Ok` / `Bouncing` / `ReportedAsSpam`). Optional emails
  check `preferences::notifications::sends` (opted in and not marked);
  everything else ignores the mark.
- The notice (`pages/delivery_notice.rs`) sits at the top of every account
  page (`account_shell`, account pages only, not admin). Try again is a
  plain POST (`/account/email-delivery/reactivate`, hidden `from` = the
  page's path, matched against `AccountPage::ALL`); success sets the
  `EmailReactivated` flash, which the notice renders with the address;
  failure redisplays the page with `ReactivationFailed`. 3 tries per hour
  per account (`allow_reactivation`). Change email links to
  `profile::pages::change_email_link()` (`/account#change-email`);
  `assets/js/dialog-link.js` on Profile opens the dialog the hash names.
- Unsubscribe links (`preferences/unsubscribe.rs`): `/unsubscribe/<usr_…>.
  <topic slug>.<base64url HMAC-SHA256>`, keyed by a random per-account key
  (`email_link_keys`, created on first use, left out of the export). They
  never expire; the request log hides them. GET only shows the question;
  POST (origin check off, the signature is the authority) takes
  `choice=on`, anything else (a mail client's `List-Unsubscribe=One-Click`)
  turns the topic off, and answers 200 with the result page. A real change
  records `notifications_updated` (channel `email_link`); turning off also
  emails "Sign-in alerts were turned off" (security bucket, 20/hour).
- Mail: `Email.headers` (name → value) goes to Postmark's `Headers` and the
  file mailer's JSON. Sign-in alerts carry `List-Unsubscribe` and
  `List-Unsubscribe-Post`.
- e2e: `support/postmark-stub.ts` on the e2e port + 2000 answers
  `/bounces/{id}/activate` (agree by default; `postmark.reactivation(id,
  …)` sets refuse or unreachable).
