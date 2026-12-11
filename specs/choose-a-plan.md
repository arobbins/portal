---
status: approved
capability: Choose a plan and pay
---

# Choose a plan and pay

## Goal
Anyone can see the plans on a public Pricing page; a signed-in account moves from the
Free plan to a paid plan by paying through Stripe, and later manages or cancels it in
Stripe's own billing portal. Visitors sign in or register first and then go straight on
to pay. Prices and plan names live in Stripe, so they can change without a deploy; the
app shows them, records which plan each account is on, keeps that record in step with
Stripe, and lets AI agents discover plans and start a Checkout for their user.

## Behaviour
- R1 Every account is on exactly one plan. Accounts without a subscription are on
  **Free**; Free is the app's own plan and isn't in Stripe.
- R2 Paid plans are the active Stripe products marked with a plan key (product metadata
  `plan_key`, e.g. `pro`). The key is the plan's stable name; its display name and price
  come from Stripe and may change. Each active recurring price of the product is offered.
  Products without a key are ignored.
- R3 The public **Pricing** page (`/pricing`, heading "Pricing", signed in or out) lists Free ("$0") and
  every paid plan with its name, price and interval ("$12 / month"), cheapest first. For a
  signed-in account, the current plan's row carries the badge "Current plan". The page
  also carries the plans as machine-readable price data for agents and search engines:
  schema.org `Product` JSON-LD per paid plan, with an `Offer` per price (`price` "12.00",
  `priceCurrency` "USD").
- R4 Each paid price shown has a button **Choose <plan name>** (e.g. "Choose Pro"), shown to
  signed-out visitors and to accounts on Free. For a signed-in account it goes to Stripe
  Checkout for that price. The Stripe customer is created on first use with the account's
  email and is reused afterwards. Checkout uses Stripe's automatic payment methods (no
  fixed list), so Link, Stripe's one-click wallet that AI agents such as Meta's Muse and
  Grok Bot pay with, and other wallets appear when they're enabled in the Stripe Dashboard.
- R19 Each paid plan with both a monthly and a yearly price has a switch **Billed
  yearly** under its price (`role="switch"`), on by default; the switches are synced,
  so flipping one flips them all and the page never mixes periods. On, each such plan
  shows its yearly price ("$120 / year"; cents only when there are some, "$99.99 / year")
  and its Choose button starts Checkout for the yearly price; off, it
  shows its monthly price and Choose uses that. The amount changes with a short
  animation (none when the person prefers reduced motion). A plan with only a monthly
  price shows it with no switch; one with only a yearly price shows "$<amount> / year"
  and no switch (server-tested, with the cents case). Free shows "$0". With JavaScript
  the switch flips without a reload and updates the address (`/pricing` when on,
  `/pricing?billing=monthly` when off); `/pricing?billing=monthly` opens with the
  switches off, and any other value with them on. Without JavaScript each switch is
  replaced by a link "Show monthly prices" or "Show yearly prices" to the other
  address. No savings note. The JSON-LD still lists every price at its real amount.
  A plan's switch only pairs prices in the currency of its cheapest price, and amounts
  use the currency's minor units (none for `jpy`, three for `kwd`; server-tested).
- R5 For a signed-out visitor, Choose is a link to Sign in, which links to Register.
  The chosen price is remembered (it travels with the registration link, so it works even
  if the link is opened in another browser): signing in goes straight on to Checkout for it, and
  registering does too once they've followed the emailed link and set a password
  (before the passkey prompt). The choice lasts as long as the registration link is
  valid, and nothing is bought until they pay in Checkout.
- R20 For a signed-out visitor, the Free plan has a **Choose Free** link (styled like
  the Choose buttons) to Register (`/register`). It carries no price: registering goes
  as usual, and once they've followed the emailed link and set a password they see the
  passkey prompt and then their account (`/account`), with nothing bought and no
  Checkout. Signed-in accounts never see it (Free shows "Current plan" when it's theirs,
  and nothing when they're on a paid plan). Works without JavaScript.
- R6 Returning from Checkout after paying lands on the Plan page, which
  shows the inline notice "Payment received. Your plan will update in a moment." until
  Stripe confirms; with JavaScript the confirmation modal (R22) opens over it. Returning
  after cancelling lands on the same page with the notice "Checkout cancelled. You
  haven't been charged." and no modal. Neither return changes the plan. With
  JavaScript, the page keeps checking after paying and updates in place, without
  reloading, as soon as Stripe confirms; without it, a reload does.
- R22 The confirmation modal (JavaScript only) opens once, on the page load that comes
  straight back from a paid Checkout; a reload or a later visit never shows it (the page
  then behaves as R6 says).
  - **Confirming**: heading "Confirming your payment…" with a spinning ring. It stays
    for at least 2 seconds, even when Stripe confirmed before the user got back, and
    checks for confirmation about once a second.
  - **Confirmed**: once 2 seconds have passed and Stripe has confirmed, the ring turns
    into a check mark with one soft pulse of accent-coloured glow, and the modal shows
    the heading "You're on <plan name>!", the line "Thanks for upgrading.", the renewal
    date in the account's time zone ("Renews Dec 4, 2026"), and, when the plan includes
    features (plan-entitlements R1), "What's unlocked" listing them with a check beside
    each (Pro: "Connected AI apps"); a plan with none shows no such list. One primary
    button, **Continue**, closes the modal; the page behind it already shows the new
    plan. Focus moves to Continue.
  - **Still waiting**: if Stripe hasn't confirmed 30 seconds after the modal opened, it
    shows the heading "Payment received", the line "Your payment went through. Your plan
    will update shortly." and a **Got it**
    button that closes it.
  - It can be closed at any time (Escape, the button labelled "Close", a click outside). If it was
    closed, or ended in Still waiting, before Stripe confirmed, the confirmed modal
    never opens later: the page updates in place when Stripe confirms and shows the
    success toast "You're on <plan name>".
  - With reduced motion the ring doesn't spin and nothing animates: the states swap
    with the check shown still.
  - The modal's accessible name is its current heading, and each state's heading and
    text sit in a `role="status"` region inside it, so screen readers announce each
    state as it changes. The 2 seconds count from when "Confirming your payment…"
    appears. The check mark and glow are judged by eye on the live result, not tests.
- R7 The plan changes only when Stripe sends a signed event. Unsigned, wrongly signed,
  or repeated events never change state. A subscription event applies the
  subscription's current state as Stripe reports it when the event is handled, whatever
  the event's age, unless a newer read of it was already applied; an invoice event older
  than the last one applied changes nothing. A
  valid event gets 200; a bad or missing signature gets 400; an event id already
  processed gets 200 and is ignored; events for an unknown customer get 200 and are
  ignored, except that a live subscription for a customer this app created, whose
  account has since been deleted, is cancelled at Stripe and its payment refunded, unless
  the deletion itself is cancelling it (R11: no refund) (server-tested: late events,
  unknown customers, deleted accounts, events between a deletion and its cancellation).
- R8 The Plan page's "Your plan" card shows the current plan. Its header
  carries a status badge beside the title, read by screen readers as "Status: <state>":
  **Free** (neutral), **Active** (green), **Cancelling** (yellow), **Past due** (red), and
  the card's action: **See plans** (a link to `/pricing`) on Free, **Manage billing** with
  a subscription, which opens Stripe's customer portal (change plan, update card,
  invoices, cancel). The body shows the plan's name large ("Free", "Pro"), then one line
  saying what happens next: "Renews Dec 25, 2026" (the account's time zone) while Active
  or Past due, "Ends Dec 25, 2026, then you're on Free." while Cancelling, nothing on
  Free; then "What's included" with each feature beside a check mark
  (plan-entitlements R7). While a
  subscription exists no second Checkout can start: Pricing shows no Choose buttons for
  that account, only "Current plan" on its plan and Manage billing.
- R9 States: Free → Active (payment confirmed) → Cancelling (cancelled, paid until the
  period ends: "Ends <date>, then you're on Free.") → Free when the period ends. Active →
  Past due when a renewal fails; the plan keeps its paid access and the page warns "Your
  last payment failed. Update your card to keep <plan name>." Past due → Active when paid,
  → Free when Stripe ends the subscription or marks it unpaid (`unpaid` counts as ended); paying the unpaid invoice later brings the plan back ("Subscribed to Pro"), unless the account has a newer live subscription, in which case the revived one is cancelled and refunded as a duplicate. Changing plan in the portal keeps the state
  and updates the plan.
- R10 Every billing change is an account event shown in the account's **Recent
  activity**: "Subscribed to Pro", "Changed plan to Business", "Cancelled Pro (ends Dec
  25, 2026)", "Payment failed for Pro", "Pro ended, back on Free", and "Checkout for Pro
  started by token <name>" when a token starts one.
- R11 Deleting an account with a subscription, by its owner or by an admin, cancels it
  at Stripe immediately with no refund. The delete warning adds "Your <plan name> subscription is cancelled now, with
  no refund." Deletion doesn't wait for Stripe's confirming event; if Stripe can't be
  reached, deletion still completes and the cancellation is retried until it succeeds
  (server-tested).
- R12 If Stripe can't be reached when choosing a plan or opening Manage billing, the
  user sees the error "Billing is unavailable right now. Try again in a few minutes." on
  the page they came from and nothing changes.
- R13 If billing isn't configured (no Stripe keys), Pricing shows only Free, the Plan and
  payment page says "Billing isn't set up yet." with no buttons, and the rest of the app
  works (server-tested: the e2e server always has billing configured).
- R14 The API and MCP can read billing and start a Checkout, so an AI agent can put its
  user on a plan and hand them the link to pay:
  - `GET /api/v1/billing/plans` (no token needed) / MCP `list_plans`: `{ "data":
    [...], "next_cursor": null }`, each paid price as `plan`, `plan_name`, `price` (the
    Stripe price id), `amount` (in the currency's smallest unit), `currency` (lowercase,
    e.g. `usd`), `interval`, `interval_count` (e.g. 3 with `month` for quarterly).
  - `GET /api/v1/billing` / MCP `get_billing`: `plan` (key, `free` on Free),
    `plan_name`, `status` (`free`, `active`, `cancelling`, `past_due`), `renews_on` and
    `ends_on` (`YYYY-MM-DD` in the account's time zone, or null).
  - `POST /api/v1/billing/checkout` with `price` / MCP `start_checkout`: returns 201
    with `checkout_url`, a Stripe Checkout link for the token's account, which the user
    (or their agent's wallet) completes; returning from it behaves as in R6. Refused with
    409 `already_subscribed` while a subscription exists (checked first), 422
    `unknown_price` for a price that isn't offered, and 503 `billing_unavailable` when
    Stripe can't be reached or billing isn't configured. An `Idempotency-Key` header
    returns the same link for a repeated request (server-tested).
  - Reading billing needs the new scope `billing:read` ("Read your billing
    (billing:read)"); starting a Checkout needs `billing:write` ("Read your billing and
    start checkouts (billing:write)"), which implies read. Other tokens get 403 with code
    `insufficient_scope`. Only the plans list works without a token. Nothing on the API
    or MCP opens the portal, changes or cancels a plan. A missing token gets 401, as
    elsewhere in the API.
- R15 Admins see "Plan: Pro" and "Status: Active" (etc.) on the admin user page, with an
  "Open in Stripe" link to `https://dashboard.stripe.com/customers/<id>` (`/test/` before
  `customers` with a test key); they can't change billing in the app.
- R16 Choose, Manage billing and the sign-in hand-off work without JavaScript (plain
  links and form posts that redirect).
- R17 If a second subscription arrives for an account that already has a live one (two
  Checkouts completed at once), the second is cancelled at Stripe and its payment fully
  refunded, once, and Recent activity (also shown to admins) records "Second Pro
  subscription cancelled and refunded". A refund Stripe reports as already made counts as
  done; when there's nothing paid to refund yet, it's cancelled without a refund and a
  warning is logged for the server; a retry after the cancellation went through still
  refunds (server-tested, except the log line).
- R21 The data export includes the account's plan and every subscription it has had,
  ended ones included (see export-my-data R3).
- R18 Changing the account's email updates the Stripe customer's email to the account's
  email at the time the update is sent, so a retried older update never overwrites a
  newer one (server-tested).

## Placement
- **Pricing** (`/pricing`): a public page linked as "Pricing" from the site header
  (signed in and out) and from the Plan page's See plans link.
- Billing section, **Plan** page (`/account/billing/plan`):
  a "Your plan" card (R8, R9 notices) replacing the Subscriptions and Payment methods
  placeholders.
- **Invoices** page (`/account/billing/invoices`): its card says "Invoices and receipts
  are in Stripe." and offers Manage billing to any account that has ever paid, including
  one back on Free; an account that never paid sees "No invoices yet."
- The account menu's billing link goes to the Plan page.
- The confirmation modal (R22) opens over the Plan page. Fixed text the
  scenarios rely on: "Confirming your payment…", "You're on <plan name>!", "Thanks for
  upgrading.", "Renews <date>", "What's unlocked", "Continue", "Your payment went
  through. Your plan will update shortly.", "Payment received", "Got it", the toast "You're on <plan name>".
- The webhook is a public `POST /webhooks/stripe`.
- Channels: UI to choose and manage; API and MCP to read and start a Checkout (R14).

## Security and abuse
- Card details never touch the app; Checkout and the portal are Stripe-hosted.
- Only a signed-in account (or its token) can start a Checkout, always for itself; no
  purchase happens without an account.
- Webhooks are verified with the signing secret; the event id is recorded so a replay
  is ignored. The Stripe secret key and webhook secret come only from config and never
  appear in logs, pages, exports or errors.
- The portal session is created for the account's own Stripe customer only, at click
  time, and never stored.
- The remembered price is only a price id, never trusted: it's checked against the
  offered prices when Checkout starts. It never changes which account pays.
- Starting Checkout (page, API or MCP) or the portal is limited to 10 times per hour per
  account; the public plans list (API and MCP) to 60 requests per minute per IP; the
  Pricing page isn't limited (server-tested; the e2e server relaxes rate limits).
- Account billing pages are personal data and are never cached (`Cache-Control:
  no-store`); the signed-out Pricing page may be cached briefly.
- No re-authentication: Stripe handles payment authentication (3-D Secure).
- Admins can't read card or invoice details through the app.
- A token can only create a Checkout link; someone still has to pay it, and the plan
  changes only through Stripe's signed events (R7).

## Not in this version
Buying without an account; teams or seats paying; trials; coupons; usage-based prices;
app-sent billing emails (Stripe sends receipts and failed-payment emails); prorated
refunds and refunds other than R17; feature gating by plan; plan switching
inside the app; tax settings (configured in Stripe); Stripe's agent payment tools
(Shared Payment Tokens, the Agentic Commerce Suite catalog, the Universal Commerce
Protocol), which don't yet support Stripe subscriptions or are in preview. Agent wallets
pay with single-use cards, so such a subscription becomes Past due at its first renewal
until the user adds a card in the portal (R9); no special handling.

## Open questions
- Admin disables an account: its subscription is left as is, unless changed.
- Link in subscription-mode Checkout is confirmed in Stripe's sandbox before launch; if
  it isn't offered there, cards and wallets still work.
- Stripe test mode in development. The e2e suite never uses the network: the app reads
  Stripe's base URL from config, and e2e points it at a local stub in `e2e/support/`
  (written with the scenarios) that serves products Pro ($12 / month, key `pro`) and
  Business ($49 / month, key `business`), hosted Checkout and portal pages, signed
  webhooks (with the e2e webhook secret) sent on demand, a recorded request log, and a
  switch to make it unreachable.

## Scenarios
- S1 Given a signed-out visitor, when they open `/pricing` (linked as "Pricing" in the
  header), then Free ("$0"), Pro and Business are listed with their prices, cheapest
  first, with "Choose Pro" and "Choose Business"; given a new account, the same page marks
  Free "Current plan", its Plan page shows "Free" with the badge "Free" and See
  plans, and its Invoices page says "No invoices yet." (covers R1, R2, R3, R8)
- S2 Given a Free account, when it clicks "Choose Pro" on Pricing and pays in Checkout,
  then it lands on the Plan page with the modal "Confirming your payment…"; once
  Stripe confirms, the modal shows "You're on Pro!", "Thanks for upgrading.", "Renews
  <date>" and "What's unlocked" with "Connected AI apps"; Continue closes it, and the
  page shows Pro, the badge "Active", "Renews <date>" and "Manage billing" without a
  reload; reloading shows no modal, and Pricing shows no Choose buttons. (covers R4, R6,
  R7, R8, R9, R22)
- S3 Given a Free account, when it cancels in Checkout, then it sees "Checkout
  cancelled. You haven't been charged." and is still on Free. (covers R6)
- S4 Given a Pro account, when its renewal fails, then the page warns "Your last payment
  failed. Update your card to keep Pro." and Pro stays current; when Stripe ends the
  subscription, it's back on Free and the Invoices page still offers Manage billing.
  (covers R9, Placement)
- S5 Given a Pro account, when it cancels in the portal, then the page shows "Ends
  <date>, then you're on Free." and the badge "Cancelling"; when the period ends, it's on
  Free. (covers R8, R9)
- S6 Given an account that subscribed to Pro, had a renewal fail, cancelled and ended,
  when it opens Recent activity, then "Subscribed to Pro", "Payment failed for Pro",
  "Cancelled Pro (ends <date>)" and "Pro ended, back on Free" are listed. (covers R10)
- S7 Given a Pro account, when it opens Delete account, then the warning says "Your Pro
  subscription is cancelled now, with no refund."; after deleting, Stripe has received the
  cancellation. (covers R11)
- S8 Given Stripe is unreachable, when a Free account clicks "Choose Pro", then it stays
  on Pricing with "Billing is unavailable right now. Try again in a few minutes." and is
  still on Free. (covers R12)
- S9 Given a Pro account and a token with `billing:read`, when it calls
  `GET /api/v1/billing`, then it gets the plan and status fields; a token without the
  scope is refused. (covers R14)
- S10 Given an admin, when they open a Pro user's admin page, then they see "Plan: Pro",
  "Status: Active" and an "Open in Stripe" link, and no billing actions. (covers R15)
- S11 Given JavaScript is off, when a Free account clicks "Choose Pro", then it reaches
  Checkout. (covers R16)
- S12 Given a Pro account, when a forged or replayed webhook says the subscription ended,
  then it stays on Pro. (covers R7)
- S13 Given a Free account and a token with `billing:write`, when it lists plans and
  starts a Checkout for Pro's price, then it gets a `checkout_url` that opens Checkout for
  Pro, paying it makes Pro current, and Recent activity lists "Checkout for Pro started
  by token <name>"; a `billing:read` token gets 403 `insufficient_scope`. (covers R10,
  R14)
- S14 Given a Pro account and a `billing:write` token, when it starts a Checkout, then
  it gets 409 `already_subscribed`; an unknown price gets 422 `unknown_price`. (covers R14)
- S15 Given no token, when anyone calls `GET /api/v1/billing/plans`, then it gets Pro and
  Business; `GET /api/v1/billing` without a token is refused. (covers R14)
- S16 Given a signed-out visitor with an account, when they click "Choose Pro" on Pricing
  and sign in, then they land in Checkout for Pro. (covers R5)
- S17 Given a signed-out visitor without an account, when they click "Choose Pro",
  follow Register, open the emailed link and set a password, then they land in Checkout
  for Pro, and paying makes Pro current. (covers R5)
- S18 Given Pro has $12 / month and $120 / year and Business only $49 / month, when a
  visitor opens Pricing, then Pro's "Billed yearly" switch is on and Pro shows
  "$120 / year", and Business shows "$49 / month" with no switch; when they turn the
  switch off, then Pro shows "$12 / month" and the address is `/pricing?billing=monthly`
  without a reload; a Free account that clicks "Choose Pro" with the switch on lands in
  Checkout for the yearly price, and with it off for the monthly price. (covers R4, R19)
- S19 Given JavaScript is off, when a visitor opens Pricing and follows "Show monthly
  prices", then the page loads at `/pricing?billing=monthly` with Pro at "$12 / month"
  and a "Show yearly prices" link. (covers R19)
- S20 Given a signed-out visitor, when they click "Choose Free" on Pricing, register,
  open the emailed link and set a password, then after the passkey prompt ("Not now")
  they land on `/account`, still on Free, and Stripe received no Checkout request; a
  signed-in Free account sees "Current plan" on Free and no "Choose Free"; a Pro account
  sees neither on Free; with JavaScript off, "Choose Free" still reaches `/register`.
  (covers R20)

- S21 Given Stripe confirms a Free account's Business subscription before it returns
  from Checkout, when it lands on the Plan page, then "Confirming your payment…"
  shows for at least 2 seconds before "You're on Business!", and there's no "What's
  unlocked". (covers R22)
- S22 Given Stripe hasn't confirmed, when 30 seconds pass after returning from paying,
  then the modal says "Your payment went through. Your plan will update shortly."; after
  "Got it", when Stripe confirms, the page shows Pro without a reload and the toast
  "You're on Pro", and no modal opens. (covers R22)
- S23 Given a Free account that just paid for Pro, when it presses Escape while the
  modal is confirming and Stripe then confirms, then the page shows Pro and the toast
  "You're on Pro", and no modal opens. (covers R22)
- S24 Given JavaScript is off, when a Free account pays for Pro, then it sees "Payment
  received. Your plan will update in a moment." and no modal; after Stripe confirms, a
  reload shows Pro. (covers R6, R16)
- S25 Given the person prefers reduced motion, when they return from paying and Stripe
  confirms, then "You're on Pro!" shows with no animation running in the modal. (covers
  R22)

## Changes
- 2026-12-11: R5: registering again for an account still awaiting a password sends a
  fresh link without the chosen price, so a stranger can't attach their own to
  someone's pending sign-up (security audit).
- 2026-12-11: R1/R2: a subscription moved to a price that isn't a paid plan (a product
  without a plan key, the `free` key, or a price Stripe doesn't have) now counts as Free
  instead of keeping its paid plan (security audit).
- 2026-12-09: the Pricing page no longer shares the API's 60-a-minute plans-list limit,
  so busy networks still see every plan.
- 2026-12-09: R14: `list_plans` names Start a checkout by its operation id and MCP tool
  name and says it needs `billing:write`, so an agent without that scope knows why the
  tool is missing (fbk_173N3E6pwtOdYkt9w11d); wording, server-tested.
- 2026-12-04: the Plan and payment page is now called Plan (wording).
- 2026-12-04: R8, R9: the Your plan card shows a status badge in its header, the plan name large, one "what's next" line and checked features; See plans moved to the header. Built UI-only.
- 2026-12-04: approved R6 and R22.
- 2026-12-04: R6 and R22: after paying, a confirmation modal (at least 2 s confirming, then "You're on <plan>!", a 30 s fallback, a toast for late confirmation) replaces the bare notice for JavaScript users.
- 2026-11-28: R9: Stripe `unpaid` ends the plan (back on Free); a later payment brings it back. R7: a newer re-read is
  never overwritten; a deleted account's subscription is never refunded by a late event.
  R14: plans list `interval_count`. R17: a retried refund after the cancellation. R19:
  one currency per switch, minor units. R21: every subscription in the export.
- 2026-11-27: approved R21.
- 2026-11-27: billing is in the data export (R21).
- 2026-11-27: approved the yearly amount display.
- 2026-11-27: approved the R7 and R18 amendment.
- 2026-11-27: R7: late subscription events apply Stripe's current state; deleted accounts'
  subscriptions are cancelled and refunded. R18: the email sent is the current one.
- 2026-11-27: with Billed yearly on, prices show the yearly amount ("$120 / year"), not per month.
- 2026-11-27: approved R20.
- 2026-11-26: Choose Free on the Free plan for signed-out visitors (R20).
- 2026-11-26: approved the reworked R19.
- 2026-11-26: R19 reworked like Linear: a synced "Billed yearly" switch in each paid plan, on by default, yearly shown per month; no savings note.
- 2026-11-26: approved R19.
- 2026-11-26: Monthly | Yearly control on Pricing (R19), one price per plan at a time.
- 2026-11-26: the duplicate-subscription refund (R17) and email sync (R18) moved from
  open questions into rules, as decided; admin deletion named in R11.
- 2026-11-25: approved.
- 2026-11-25: public Pricing page; signed-out visitors sign in or register first and go
  straight on to Checkout; the Plan page shows the current plan with See plans; public
  plans endpoint; billing changes named as Recent activity entries.
- 2026-11-25: Link via automatic payment methods; API and MCP can list plans and start
  a Checkout (`billing:write`).
- 2026-11-25: drafted; wording, webhook responses, auto-update and Invoices access added
  after the scenario writer's report.
