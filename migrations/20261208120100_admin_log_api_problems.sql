ALTER TABLE admin_log
    ALTER COLUMN target_public_id DROP NOT NULL,
    ALTER COLUMN target_email DROP NOT NULL,
    ADD COLUMN subject TEXT CHECK (char_length(subject) BETWEEN 1 AND 400);

ALTER TABLE admin_log ADD CONSTRAINT admin_log_target_or_subject CHECK (
    (target_public_id IS NULL) = (target_email IS NULL)
    AND (target_public_id IS NULL) <> (subject IS NULL)
);

ALTER TABLE admin_log DROP CONSTRAINT admin_log_action_check;
ALTER TABLE admin_log ADD CONSTRAINT admin_log_action_check CHECK (
    action IN (
        'account_deleted',
        'account_disabled',
        'account_enabled',
        'admin_granted',
        'admin_revoked',
        'api_problem_fixed',
        'signed_out_everywhere',
        'verification_resent'
    )
);
