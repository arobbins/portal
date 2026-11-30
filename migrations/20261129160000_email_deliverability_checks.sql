DROP TABLE email_link_keys;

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
        'terms_agreed',
        'terms_shown',
        'time_zone_changed',
        'two_factor_disabled',
        'two_factor_enabled',
        'verification_resent'
    )
);
