CREATE TABLE webhook_feeds (
    ip TEXT NOT NULL,
    port INT NOT NULL,
    webhook_id BIGINT NOT NULL,
    webhook_token BIGINT NOT NULL,
    guild_id BIGINT NOT NULL,
    PRIMARY KEY (ip, port, webhook_id, webhook_token)
);

ALTER TABLE update_feeds RENAME TO standard_feeds;
ALTER TABLE message_status_feeds RENAME TO edit_feeds;
