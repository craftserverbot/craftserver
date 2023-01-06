CREATE TABLE message_status_feeds (
    feed_id SERIAL PRIMARY KEY,
    ip TEXT NOT NULL,
    port INT NOT NULL,
    message_id BIGINT NOT NULL,
    channel_id BIGINT NOT NULL,
    guild_id BIGINT NOT NULL
);
