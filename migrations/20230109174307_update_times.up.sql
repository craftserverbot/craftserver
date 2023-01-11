ALTER TABLE update_feeds ADD refresh_mins SMALLINT NOT NULL DEFAULT 20;
ALTER TABLE message_status_feeds ADD refresh_mins SMALLINT NOT NULL DEFAULT 20;
