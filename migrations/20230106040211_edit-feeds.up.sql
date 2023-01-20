CREATE TABLE message_status_feeds (
    ip TEXT NOT NULL,
    port INT NOT NULL,
    message_id BIGINT, -- null if the message has been deleted
    channel_id BIGINT NOT NULL,
    guild_id BIGINT NOT NULL,
    PRIMARY KEY (ip, port, channel_id)
);
