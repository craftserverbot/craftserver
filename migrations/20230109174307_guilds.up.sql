CREATE TABLE guilds (
    id BIGINT PRIMARY KEY,
    feed_refresh_mins SMALLINT NOT NULL DEFAULT 15
);

CREATE TABLE guild_disabled_features (
    guild_id BIGINT NOT NULL,
    name TEXT NOT NULL,
    PRIMARY KEY (guild_id, name)
);
