CREATE TABLE update_feeds (
    feed_id SERIAL PRIMARY KEY,
    ip TEXT NOT NULL,
    port SMALLINT NOT NULL,
    channel_id BIGINT NOT NULL,
    server_id BIGINT NOT NULL
);
