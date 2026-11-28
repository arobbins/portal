ALTER TABLE jobs DROP CONSTRAINT jobs_kind_check;
ALTER TABLE jobs ADD CONSTRAINT jobs_kind_check CHECK (
    kind IN (
        'send_email',
        'send_password_reset',
        'send_email_change',
        'send_registration',
        'cleanup',
        'cancel_stripe_subscription',
        'update_stripe_customer_email'
    )
);
