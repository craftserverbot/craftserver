use sqlx::{query, query_as, PgPool};

use crate::feed_utils::FeedIdentity;

#[derive(Debug)]
pub struct StandardFeed {
    pub ip: String,
    pub port: i32,
    pub channel_id: i64,
    pub guild_id: i64,
    pub last_data_hash: Option<String>,
    pub webhook_id: Option<i64>,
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
    pub async fn get(db_pool: &PgPool, identity: FeedIdentity) -> sqlx::Result<Self> {
        query_as!(
            Self,
            "select * from standard_feeds where ip = $1 and port = $2 and channel_id = $3;",
            identity.address,
            identity.port,
            identity.channel_id
        )
        .fetch_one(db_pool)
        .await
    }
}

#[derive(Debug)]
pub struct EditFeed {
    pub ip: String,
    pub port: i32,
    pub channel_id: i64,
    pub guild_id: i64,
    pub message_id: Option<i64>,
    pub webhook_id: Option<i64>,
}

impl EditFeed {
    pub async fn all_from_guild(
        db_pool: &PgPool,
        guild_id: i64,
    ) -> Result<Vec<EditFeed>, sqlx::Error> {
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
    pub async fn get(db_pool: &PgPool, identity: FeedIdentity) -> sqlx::Result<Self> {
        query_as!(
            Self,
            "select * from edit_feeds where ip = $1 and port = $2 and channel_id = $3;",
            identity.address,
            identity.port,
            identity.channel_id
        )
        .fetch_one(db_pool)
        .await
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
