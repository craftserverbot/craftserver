CREATE TABLE update_feeds (
    ip TEXT NOT NULL,
    port INT NOT NULL,
    channel_id BIGINT NOT NULL,
    guild_id BIGINT NOT NULL,
    PRIMARY KEY (ip, port, channel_id)
);
