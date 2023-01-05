CREATE TABLE update_feeds (
    feed_id SERIAL PRIMARY KEY,
    ip TEXT NOT NULL,
    port INT NOT NULL,
    channel_id BIGINT NOT NULL,
    guild_id BIGINT NOT NULL
);
