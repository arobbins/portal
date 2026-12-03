---
status: approved
capability: Email deliverability
unbuilt: S6
---

# Email deliverability

## Goal
The app notices when an account's address can't receive email, tells the person so
they can fix it, and stops sending optional email there. Optional emails can be turned
off from the email itself in one click, as mail providers expect, without signing in.
Newsletter sending is not part of this; it reuses both pieces when it arrives.

## Behaviour
- R1 Postmark reports bounces and spam complaints to a webhook (`POST /webhooks/postmark`)
  protected by HTTP Basic credentials from the app's configuration; wrong or missing
  credentials get 401 and change nothing; a valid report gets 200, including for an
  address no account uses (ignored) and a report already handled (server-tested).
- R2 A **hard bounce** or a **spam complaint** for an account's current address marks
  the account as **not receiving email**, with the reason and when. Soft bounces and
  other report types change nothing. A report for an address the account no longer
  uses changes nothing (server-tested).
- R3 While marked, optional emails (today only sign-in alerts) are not sent to the
  account. Everything else is still sent: links the person asks for (registration,
  password reset, email change), security notices and receipts (server-tested).
- R4 While marked, every account page shows a notice at the top. Hard bounce: "Emails
  to <address> are bouncing, so you may miss sign-in alerts and other messages." with
  **Change email** (a link to Profile, `/account`, that opens the existing Change email
  dialog there) and **Try again**. Spam complaint: "Emails to <address> were reported as spam, so we've stopped
  sending optional emails." with **Change email** only.
- R5 **Try again** asks Postmark to accept the address again and, if it agrees, clears
  the mark and shows "We'll send to <address> again." as a toast on the page it was
  pressed on; if Postmark refuses or can't be reached, the mark stays and the notice
  says "We couldn't reactivate <address>. Try changing your email instead." At most 3 tries per hour per account (server-tested).
  Works without JavaScript (a POST form).
- R6 Confirming a new email address clears the mark.
- R7 Recent activity records "Emails started bouncing", "Emails were reported as spam"
  and "Emails reactivated" (from Try again or an email change).
- R8 The admin user page shows "Email delivery: Bouncing since <date>", "Email
  delivery: Reported as spam since <date>" (dates like "Nov 29, 2026", in the admin's
  time zone) or "Email delivery: OK", read-only.
- R9 Every sign-in alert email carries a one-click unsubscribe (headers
  `List-Unsubscribe` with the link and `List-Unsubscribe-Post: List-Unsubscribe=One-Click`)
  and the same link in its footer, "Turn off these alerts". The link is signed for that
  account and topic, needs no sign-in and never expires; a tampered or unknown link
  shows "This link isn't valid." (400) and changes nothing.
- R10 Opening the link (GET) never changes anything: it shows the heading "Turn off new
  sign-in alerts?" and a **Turn off alerts** button. Pressing it, or a mail client's
  one-click POST to the same link (answered 200 with the same page, no redirect), turns
  the topic off and shows "New sign-in alerts
  are off." with a **Turn them back on** button (which turns them on again and shows
  "New sign-in alerts are on."). Turning off something already off changes nothing.
- R11 Each real change from the link is recorded like a change in Settings ("Notification
  settings changed"), and turning alerts off this way emails the account "Sign-in
  alerts were turned off" with a link to Settings → Notifications to turn them back on.
  This email is a security notice: it is sent even though alerts are now off.
- R13 In development and tests, the file mailer records each email's extra headers
  (as `headers`, name to value) next to its subject and body, so a test can read
  `List-Unsubscribe`.
- R12 The data export's account data includes whether the address is marked, the reason
  and the date.

## Placement
- Notice on every account page (R4), Profile's Change email dialog (R4, R6), admin user
  page (R8), `/webhooks/postmark` (R1), `/unsubscribe/<token>` (R9, R10). Fixed text the
  scenarios rely on: the R4 sentences and buttons, the R5 messages, the R7 entries, the
  R8 lines, "Turn off these alerts", "This link isn't valid.", the R10 heading, buttons
  and messages, the R11 email subject.

## Security and abuse
- The webhook is the only way a mark is set; its credentials are configuration only,
  compared in constant time, never logged. Report bodies are untrusted: only the
  address, type, bounce id and time are kept.
- The unsubscribe link only turns one optional topic off or on for one account; it
  can't sign in, change anything else, or reveal the address (the page doesn't show
  it). Anyone holding an alert email can turn alerts off, which R11's email reveals.
- The one-click POST comes from mail providers, not a browser, so the unsubscribe link
  accepts it without the usual same-origin check; the signed link is its only
  authority and it can do nothing beyond R10.
- Try again is rate limited (R5). Nothing beyond the CLAUDE.md invariants otherwise.

## Not in this version
Sending newsletters, Postmark message streams, soft-bounce counting, admin clearing a
mark, delivery or open tracking, other providers' webhooks.

## Open questions
- Configuration names `POSTMARK_WEBHOOK_USER` and `POSTMARK_WEBHOOK_PASSWORD`; with
  neither set the webhook answers 404. Unless changed.
- The notice uses the warning tone. Unless changed.
- Postmark's API address is configurable (`POSTMARK_API_BASE`, default Postmark's), so
  the e2e server points Try again at a stub (`e2e/support/postmark-stub.ts`) that can be
  told to agree or refuse, as `stripe-stub.ts` does for Stripe. Unless changed.

## Scenarios
- S1 Given an account, when Postmark posts a hard bounce for its address with the right
  credentials, then every account page shows the bouncing notice with Change email and
  Try again, recent activity shows "Emails started bouncing", and the admin user page
  shows "Email delivery: Bouncing since …" (covers R1, R2, R4, R7, R8).
- S2 Given a marked account, when it presses Try again and Postmark agrees, then it sees
  "We'll send to <address> again.", the notice is gone and activity shows "Emails
  reactivated"; when Postmark refuses, the notice says "We couldn't reactivate …" and
  stays; Try again also works with JavaScript off (covers R5, R7).
- S3 Given a spam complaint for an account, then the notice says "were reported as spam"
  and offers only Change email, and activity shows "Emails were reported as spam"; after
  confirming a new address the notice is gone and activity shows "Emails reactivated"
  (covers R2, R4, R6, R7).
- S4 Given a marked account with sign-in alerts on, when it signs in from a new browser,
  then no alert email is sent; when it requests a password reset, the reset email is
  sent (covers R3).
- S5 Given a webhook post with wrong credentials, or a soft bounce, then nothing is
  marked (covers R1, R2).
- S6 Given a sign-in alert email, then it has the List-Unsubscribe headers and a "Turn
  off these alerts" link; opening it signed out shows "Turn off new sign-in alerts?"
  and alerts are still on; pressing Turn off alerts shows "New sign-in alerts are
  off.", Settings shows the switch off, activity shows "Sign-in alerts turned off",
  and a "Sign-in alerts were turned off" email arrives; Turn them back on turns them on
  and activity then also shows "Sign-in alerts turned on" (covers R9, R10, R11, R13).
- S7 Given the one-click POST a mail client sends, then alerts turn off with no page
  visit (covers R9, R10).
- S8 Given a tampered unsubscribe link, then it shows "This link isn't valid." and
  nothing changes: activity shows neither "Sign-in alerts turned off" nor "Sign-in
  alerts turned on" (covers R9).
- Server-tested: the 404 without credentials configured, repeated and unknown-address
  reports (R1, R2), what is and isn't sent
  while marked (R3), the Try again limit (R5), the export fields (R12).

## Changes
- 2026-12-02: amendment approved.
- 2026-12-02: activity wording for sign-in alerts follows recent-activity R7 (S6, S8).
- 2026-11-29: approved.
- 2026-11-29: drafted; Change email link, toast, date format, one-click status, the
  file mailer's headers (R13) and extra scenario checks filled in after the scenario
  writer's report.
