CREATE TABLE historical_server_data (
    id BIGSERIAL PRIMARY KEY,
    ip TEXT NOT NULL,
    port INTEGER NOT NULL,
    is_bedrock BOOLEAN NOT NULL,
    was_online BOOLEAN NOT NULL,
    players_online INTEGER NOT NULL,
    ping_time TIMESTAMP WITH TIME ZONE NOT NULL
);
CREATE INDEX historical_server_data_ping_time_idx ON historical_server_data (ping_time);
