ALTER TABLE guilds ADD joined_before_verification boolean;
UPDATE guilds SET joined_before_verification = true;
ALTER TABLE guilds ALTER COLUMN joined_before_verification SET DEFAULT false;
ALTER TABLE guilds ALTER COLUMN joined_before_verification SET NOT NULL;
