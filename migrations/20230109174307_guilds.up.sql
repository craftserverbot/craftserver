CREATE TABLE guilds (
    id BIGINT PRIMARY KEY,
    feed_refresh_mins SMALLINT NOT NULL DEFAULT 15,
    disabled_features TEXT[] NOT NULL DEFAULT '{}'
);
