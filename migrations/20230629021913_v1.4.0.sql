-- add feed id
ALTER TABLE standard_feeds ADD id serial;
ALTER TABLE edit_feeds ADD id serial;
ALTER TABLE standard_feeds ALTER COLUMN id SET NOT NULL;
ALTER TABLE edit_feeds ALTER COLUMN id SET NOT NULL;

-- replace feed primary key with id
ALTER TABLE standard_feeds DROP CONSTRAINT update_feeds_pkey;
ALTER TABLE edit_feeds DROP CONSTRAINT message_status_feeds_pkey;
ALTER TABLE standard_feeds ADD PRIMARY KEY (id);
ALTER TABLE edit_feeds ADD PRIMARY KEY (id);
