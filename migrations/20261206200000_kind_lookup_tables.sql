CREATE TABLE account_event_kinds (kind TEXT PRIMARY KEY);
INSERT INTO account_event_kinds (kind) VALUES
    ('account_created'),
    ('account_disabled'),
    ('account_enabled'),
    ('admin_granted'),
    ('admin_revoked'),
    ('api_feedback_sent'),
    ('api_token_created'),
    ('api_token_revoked'),
    ('app_connected'),
    ('app_disconnected'),
    ('checkout_started'),
    ('data_exported'),
    ('device_signed_out'),
    ('duplicate_subscription_refunded'),
    ('email_bouncing'),
    ('email_change_requested'),
    ('email_changed'),
    ('email_reactivated'),
    ('email_reported_as_spam'),
    ('email_verified'),
    ('newsletter_subscribed'),
    ('newsletter_unsubscribed'),
    ('notifications_updated'),
    ('other_devices_signed_out'),
    ('passkey_added'),
    ('passkey_prompt_declined'),
    ('passkey_prompt_snoozed'),
    ('passkey_removed'),
    ('passkey_renamed'),
    ('password_changed'),
    ('password_reset'),
    ('payment_failed'),
    ('plan_changed'),
    ('profile_updated'),
    ('recovery_code_used'),
    ('recovery_codes_regenerated'),
    ('signed_in'),
    ('signed_out_everywhere'),
    ('subscribed'),
    ('subscription_cancelled'),
    ('subscription_ended'),
    ('terms_agreed'),
    ('terms_shown'),
    ('time_zone_changed'),
    ('two_factor_disabled'),
    ('two_factor_enabled'),
    ('verification_resent');

ALTER TABLE account_events DROP CONSTRAINT account_events_kind_check;
ALTER TABLE account_events
    ADD CONSTRAINT account_events_kind_fkey FOREIGN KEY (kind) REFERENCES account_event_kinds (kind);

CREATE TABLE job_kinds (kind TEXT PRIMARY KEY);
INSERT INTO job_kinds (kind) VALUES
    ('send_email'),
    ('send_password_reset'),
    ('send_email_change'),
    ('send_registration'),
    ('cleanup'),
    ('cancel_stripe_subscription'),
    ('update_stripe_customer_email');

ALTER TABLE jobs DROP CONSTRAINT jobs_kind_check;
ALTER TABLE jobs ADD CONSTRAINT jobs_kind_fkey FOREIGN KEY (kind) REFERENCES job_kinds (kind);
