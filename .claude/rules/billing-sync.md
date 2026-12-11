---
paths:
  - "src/billing.rs"
  - "src/billing/actions/sync.rs"
  - "src/billing/actions/sync/**"
  - "src/billing/actions/webhook.rs"
  - "src/billing/webhook.rs"
  - "src/billing/jobs.rs"
  - "src/billing/queries.rs"
---

# Billing: webhook sync, deletion and jobs

- The plan changes only in `actions/sync.rs` (subscription events) and
  `actions/sync/invoice.rs` (invoice events), from signed webhooks
  (`POST /webhooks/stripe`): the network lookup of the price happens
  before the transaction; the event id is recorded in the same transaction
  as the change, so a failed apply is retried by Stripe. Events record
  account events with channel `stripe`.
- A subscription event is re-read from Stripe (`GET /v1/subscriptions/{id}`,
  customer expanded) before the transaction and its current state applied
  whatever the event's age (`Snapshot::Current { fetched_at }`, `env.now()`
  just before the GET, stored as `subscriptions.synced_at`); under the
  lock a re-read fetched before the stored `synced_at` is refused
  (`OutOfOrder`). Data as sent (invoice events, a 404 re-read) is refused
  when older than `last_event_at`. A known subscription on a price that
  isn't a paid plan (no or `free` plan key, or no such price) is recorded
  as Free with that price (`free_plan` logs a warning); only a Stripe
  error keeps the stored plan, and the event is retried. An unknown
  subscription on such a price is ignored. Stripe `unpaid` (like `canceled`)
  is Ended; only `past_due` is Past due. A fresh re-read that shows an
  Ended row live again (an unpaid invoice paid later) revives it
  (`is_revival`, "Subscribed"), or refunds it as a duplicate when the
  account already has another live subscription.
- One live subscription per account (partial unique index, customer row
  locked `FOR UPDATE`); a second is cancelled and refunded by a job, once
  per Stripe subscription id (`duplicate_subscriptions`). The refund reads
  the latest invoice with `expand[]=data.payments` and refunds the paid
  `payments.data[].payment` (`payment_intent` or `charge`), falling back to
  the pre-basil invoice fields; `charge_already_refunded` counts as done. A
  DELETE that Stripe refuses because the subscription is already cancelled
  (404, `resource_missing`, "canceled subscription") counts as done, so a
  retry still reaches the refund.
- Stripe calls never run inside a transaction. A transaction that locks
  both a `billing_customers` row and its `users` or `subscriptions` row
  locks the customer first (subscription events by customer id, invoice
  events with `query_lock_customer_of_subscription`; admin deletion uses
  `lock_before_deleting`), or they deadlock.
- Deleting an account (`cancel_before_deleting`) locks its
  `billing_customers` row, records the live subscription in
  `cancelled_subscriptions` (no `user_id`, so it survives the cascade;
  cleanup drops rows after the 30-day Stripe event retention) and enqueues
  `CancelStripeSubscription { refund: false }`, all in the deletion's
  transaction. A live subscription for an unknown customer is cancelled
  and refunded only when it isn't in `cancelled_subscriptions`
  (`AlreadyCancelledOnDeletion`) and the customer's metadata names this app
  (`app` = `Config::origin()`) and a `usr_…` that no longer exists.
- An email change enqueues `UpdateStripeCustomerEmail`, which sends the
  email the account has when it runs (nothing if the customer is gone).
