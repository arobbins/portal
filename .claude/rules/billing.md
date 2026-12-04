---
paths:
  - "src/billing.rs"
  - "src/billing/**"
  - "src/stripe.rs"
  - "src/stripe/**"
---

# Billing (Stripe)

- Spec: `specs/choose-a-plan.md` (approved; change it first). Webhook
  sync, deletion and jobs: `billing-sync.md`.
- `src/stripe.rs` is infrastructure: a form-encoded REST client built once
  in `Config` from `STRIPE_SECRET_KEY` + `STRIPE_WEBHOOK_SECRET` (both or
  neither; neither = billing off) and `STRIPE_API_BASE` (no `/v1`). Every
  request pins `Stripe-Version: API_VERSION` (`2025-03-31.basil`: period
  ends on the item, `invoice.parent.subscription_details`,
  `invoice.payments`); read only fields of that version. Its `Debug` never
  shows the keys; `get_cached` keeps a GET for 60 s. `verify_signature`
  checks `Stripe-Signature` (HMAC-SHA256 of `t.body` keyed by the whole
  `whsec_…`, 5-minute tolerance).
- Plans are Stripe products with metadata `plan_key` (`catalog.rs`); Free
  is the app's own. Checkout only accepts a price in the active catalog.
  `load_catalog` follows `has_more` / `starting_after` (at most 10 pages of
  100, each page cached). Amounts use the currency's minor units
  (`money.rs`: 0 for `jpy` etc., 3 for `kwd` etc., else 2) in `money`
  and `decimal_amount`.
- Pricing shows one `BillingPeriod` (`period.rs`; yearly by default,
  `?billing=monthly` only for exactly `monthly`) everywhere at once:
  `pages/plan_offers.rs` groups prices per plan into `OfferPrices` (both,
  yearly only, single), keeping only prices in the currency of the plan's
  first (cheapest) price, so the switch never changes currency;
  `pages/pricing_periods.rs` renders a "Billed yearly" `toggle` per plan
  with both, all bound to one `yearly` signal (`flipped` adds the price
  animation class only after a flip), and one Choose button whose hidden
  price input is `:value`-bound. Without JS a `<noscript>` link replaces
  the switch (`:has()` hides the toggle). The JSON-LD lists every price.
- Returning paid (`/account/checkout/paid`) sets `checkout_pending` and a
  one-time `checkout_returned`; the Plan page takes the latter and only
  then renders the confirmation modal (`pages/payment_confirmation.rs`,
  R22). The `your_plan` shard polls once a second while pending; when the
  subscription appears it renders a one-shot `p-billing__signal` span whose
  `@animationend` fills the page-level `Arrival` record (heading, renewal,
  unlocked feature markers) and moves the modal's `stage` signal
  (Confirmed after the 2 s minimum, or the toast once it was closed or
  Still waiting). Every modal text is a `$(…)` of `stage`, so nothing
  hidden sits in the DOM.
- What each plan includes (`features` in `get_billing`): `plan-entitlements.md`.
- `export.rs` gives the data export `billing.csv` from `billing_of` (the
  API's plan, status and dates) plus the customer id, and
  `subscriptions.csv` (every row, ended ones too); nothing from Stripe.
- Only a token's or a connected app's Checkout records an event (`checkout_started`).
- The Stripe customer's idempotency key is `customer-<usr_…>-<16 hex of
  sha256(email, name)>`, so changed details never reuse a key.
- Checkout and the portal share 10 per hour per account; the public plans
  list 60 per minute per IP. `Idempotency-Key` (API) is stored in
  `checkout_requests` for a day and also sent to Stripe.
- Rust tests run against `testing::FakeStripe` (a local axum server: it
  pages lists, records `Stripe-Version`, answers basil invoices, and
  refuses a second DELETE of a subscription like Stripe); e2e uses
  `e2e/support/stripe-stub.ts`.
