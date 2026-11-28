ALTER TABLE api_feedback
    ADD COLUMN connection_public_id TEXT CHECK (connection_public_id ~ '^app_[A-Za-z0-9]{20}$');
