CREATE TABLE cancelled_subscriptions (
    stripe_subscription_id TEXT PRIMARY KEY CHECK (stripe_subscription_id ~ '^sub_[A-Za-z0-9_]{1,250}$'),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_cancelled_subscriptions_created ON cancelled_subscriptions (created_at);

ALTER TABLE subscriptions ADD COLUMN synced_at TIMESTAMPTZ;
