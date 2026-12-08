CREATE TABLE api_problem_counts (
    id BIGSERIAL PRIMARY KEY,
    endpoint TEXT NOT NULL CHECK (char_length(endpoint) BETWEEN 1 AND 100),
    code TEXT NOT NULL CHECK (char_length(code) BETWEEN 1 AND 100),
    field TEXT NOT NULL CHECK (char_length(field) <= 100),
    user_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    client TEXT NOT NULL CHECK (char_length(client) >= 1),
    count BIGINT NOT NULL CHECK (count > 0),
    first_seen_at TIMESTAMPTZ NOT NULL,
    last_seen_at TIMESTAMPTZ NOT NULL,
    CHECK (first_seen_at <= last_seen_at)
);

CREATE UNIQUE INDEX api_problem_counts_signal_account_client
    ON api_problem_counts (endpoint, code, field, user_id, client);
CREATE INDEX api_problem_counts_user_id ON api_problem_counts (user_id);
