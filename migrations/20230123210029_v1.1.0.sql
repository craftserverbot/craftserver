CREATE TABLE guilds (
    id BIGINT PRIMARY KEY,
    feed_refresh_mins SMALLINT NOT NULL DEFAULT 15
);

CREATE TABLE guild_disabled_features (
    guild_id BIGINT NOT NULL,
    name TEXT NOT NULL,
    PRIMARY KEY (guild_id, name)
);

CREATE TABLE message_status_feeds (
    ip TEXT NOT NULL,
    port INT NOT NULL,
    message_id BIGINT, -- null if the message has been deleted
    channel_id BIGINT NOT NULL,
    guild_id BIGINT NOT NULL,
    PRIMARY KEY (ip, port, channel_id)
);

CREATE TABLE update_feeds (
    ip TEXT NOT NULL,
    port INT NOT NULL,
    channel_id BIGINT NOT NULL,
    guild_id BIGINT NOT NULL,
    PRIMARY KEY (ip, port, channel_id)
);
