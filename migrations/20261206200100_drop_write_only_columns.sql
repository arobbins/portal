ALTER TABLE users DROP COLUMN updated_at;
ALTER TABLE subscriptions DROP COLUMN updated_at;
ALTER TABLE oauth_connections DROP COLUMN updated_at;
ALTER TABLE user_passkeys DROP COLUMN aaguid;
ALTER TABLE known_devices DROP COLUMN first_seen_at;
