ALTER TABLE update_feeds RENAME TO standard_feeds;
ALTER TABLE message_status_feeds RENAME TO edit_feeds;

ALTER TABLE standard_feeds ADD webhook_id BIGINT;
ALTER TABLE edit_feeds ADD webhook_id BIGINT;
