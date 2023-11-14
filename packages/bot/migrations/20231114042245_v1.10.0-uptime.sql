CREATE TABLE uptime_pings (
    id BIGSERIAL PRIMARY KEY,
    ip TEXT NOT NULL,
    port INTEGER NOT NULL,
    is_bedrock BOOLEAN NOT NULL,
    was_online BOOLEAN NOT NULL,
    expires_after TIMESTAMP WITH TIME ZONE NOT NULL
);
CREATE INDEX uptime_pings_expires_after_idx ON uptime_pings (expires_after);
