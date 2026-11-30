CREATE TABLE email_deliverability (
    user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    email TEXT NOT NULL,
    reason TEXT NOT NULL CHECK (reason IN ('hard_bounce', 'spam_complaint')),
    bounce_id BIGINT NOT NULL,
    reported_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE postmark_reports (
    bounce_id BIGINT PRIMARY KEY,
    received_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_postmark_reports_received ON postmark_reports (received_at);

CREATE TABLE email_link_keys (
    user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    signing_key UUID NOT NULL DEFAULT gen_random_uuid(),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

ALTER TABLE account_events DROP CONSTRAINT account_events_channel_check;
ALTER TABLE account_events ADD CONSTRAINT account_events_channel_check CHECK (
    channel IN ('browser', 'api_token', 'app', 'admin', 'console', 'stripe', 'postmark', 'email_link')
);

ALTER TABLE account_events DROP CONSTRAINT account_events_kind_check;
ALTER TABLE account_events ADD CONSTRAINT account_events_kind_check CHECK (
    kind IN (
        'account_created',
        'account_disabled',
        'account_enabled',
        'admin_granted',
        'admin_revoked',
        'api_feedback_sent',
        'api_token_created',
        'api_token_revoked',
        'app_connected',
        'app_disconnected',
        'checkout_started',
        'data_exported',
        'device_signed_out',
        'duplicate_subscription_refunded',
        'email_bouncing',
        'email_change_requested',
        'email_changed',
        'email_reactivated',
        'email_reported_as_spam',
        'email_verified',
        'newsletter_subscribed',
        'newsletter_unsubscribed',
        'notifications_updated',
        'other_devices_signed_out',
        'passkey_added',
        'passkey_prompt_declined',
        'passkey_prompt_snoozed',
        'passkey_removed',
        'passkey_renamed',
        'password_changed',
        'password_reset',
        'payment_failed',
        'plan_changed',
        'profile_updated',
        'recovery_code_used',
        'recovery_codes_regenerated',
        'signed_in',
        'signed_out_everywhere',
        'subscribed',
        'subscription_cancelled',
        'subscription_ended',
        'time_zone_changed',
        'two_factor_disabled',
        'two_factor_enabled',
        'verification_resent'
    )
);
