CREATE TABLE api_users (
    token TEXT PRIMARY KEY,
    discord_token TEXT NOT NULL,
    refresh_token TEXT NOT NULL,
    expires_at TIMESTAMP WITH TIME ZONE NOT NULL
);
