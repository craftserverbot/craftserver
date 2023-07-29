CREATE TYPE sidebar_feed_component AS ENUM
    ('player_count', 'player_count_and_limit', 'is_online', 'ping_latency');

CREATE TABLE sidebar_feeds (
    id SERIAL PRIMARY KEY,
    ip TEXT NOT NULL,
    port INT NOT NULL,
    channel_id BIGINT UNIQUE NOT NULL,
    guild_id BIGINT NOT NULL,
    component sidebar_feed_component NOT NULL
);
