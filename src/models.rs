use sqlx::{query, query_as, PgPool};

#[derive(Debug)]
pub struct StandardFeed {
    pub ip: String,
    pub port: i32,
    pub channel_id: i64,
    pub guild_id: i64,
    pub last_data_hash: Option<String>,
}

impl StandardFeed {
    pub async fn all_from_guild(db_pool: &PgPool, guild_id: i64) -> Result<Vec<Self>, sqlx::Error> {
        query_as!(
            Self,
            "select * from standard_feeds where guild_id = $1;",
            guild_id
        )
        .fetch_all(db_pool)
        .await
    }
    pub async fn all_guilds(db_pool: &PgPool) -> Result<Vec<i64>, sqlx::Error> {
        query!("select distinct (guild_id) from standard_feeds;")
            .fetch_all(db_pool)
            .await
            .map(|rows| rows.into_iter().map(|row| row.guild_id).collect())
    }
}

#[derive(Debug)]
pub struct EditFeed {
    pub ip: String,
    pub port: i32,
    pub channel_id: i64,
    pub guild_id: i64,
    pub message_id: Option<i64>,
}

impl EditFeed {
    pub async fn all_from_guild(db_pool: &PgPool, guild_id: i64) -> Result<Vec<Self>, sqlx::Error> {
        query_as!(
            Self,
            "select * from edit_feeds where guild_id = $1;",
            guild_id
        )
        .fetch_all(db_pool)
        .await
    }
    pub async fn all_guilds(db_pool: &PgPool) -> Result<Vec<i64>, sqlx::Error> {
        query!("select distinct (guild_id) from edit_feeds;")
            .fetch_all(db_pool)
            .await
            .map(|rows| rows.into_iter().map(|row| row.guild_id).collect())
    }
}

#[derive(Debug)]
pub struct WebhookFeed {
    pub ip: String,
    pub port: i32,
    pub webhook_id: i64,
    pub webhook_token: String,
    pub guild_id: i64,
    pub last_data_hash: Option<String>,
}

impl WebhookFeed {
    pub async fn all_from_guild(db_pool: &PgPool, guild_id: i64) -> Result<Vec<Self>, sqlx::Error> {
        query_as!(
            Self,
            "select * from webhook_feeds where guild_id = $1;",
            guild_id
        )
        .fetch_all(db_pool)
        .await
    }
    pub async fn all_guilds(db_pool: &PgPool) -> Result<Vec<i64>, sqlx::Error> {
        query!("select distinct (guild_id) from webhook_feeds;")
            .fetch_all(db_pool)
            .await
            .map(|rows| rows.into_iter().map(|row| row.guild_id).collect())
    }
}

#[derive(Debug)]
pub struct Guild {
    pub id: i64,
    pub feed_refresh_mins: i16,
}

impl Guild {
    pub async fn all(db_pool: &PgPool) -> Result<Vec<Guild>, sqlx::Error> {
        query_as!(Guild, "select * from guilds;")
            .fetch_all(db_pool)
            .await
    }
    pub async fn all_ids(db_pool: &PgPool) -> Result<Vec<i64>, sqlx::Error> {
        query!("select (id) from guilds;")
            .fetch_all(db_pool)
            .await
            .map(|rows| rows.into_iter().map(|row| row.id).collect())
    }
    pub async fn create_if_missing(db_pool: &PgPool, id: i64) -> Result<(), sqlx::Error> {
        sqlx::query!(
            "insert into guilds (id) values ($1) on conflict do nothing;",
            id
        )
        .execute(db_pool)
        .await?;
        Ok(())
    }
}
