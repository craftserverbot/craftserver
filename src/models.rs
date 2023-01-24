use sqlx::{query, query_as, PgPool};

use crate::GuildFeature;

#[derive(Debug)]
pub struct UpdateFeed {
    pub ip: String,
    pub port: i32,
    pub channel_id: i64,
    pub guild_id: i64,
    pub last_data_hash: Option<String>,
}

impl UpdateFeed {
    pub async fn all_from_guild(
        db_pool: &PgPool,
        guild_id: i64,
    ) -> Result<Vec<UpdateFeed>, sqlx::Error> {
        query_as!(
            UpdateFeed,
            "select * from update_feeds where guild_id = $1;",
            guild_id
        )
        .fetch_all(db_pool)
        .await
    }
    pub async fn all_guilds(db_pool: &PgPool) -> Result<Vec<i64>, sqlx::Error> {
        query!("select distinct (guild_id) from update_feeds;")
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
    pub async fn all_from_guild(
        db_pool: &PgPool,
        guild_id: i64,
    ) -> Result<Vec<EditFeed>, sqlx::Error> {
        query_as!(
            EditFeed,
            "select * from message_status_feeds where guild_id = $1;",
            guild_id
        )
        .fetch_all(db_pool)
        .await
    }
    pub async fn all_guilds(db_pool: &PgPool) -> Result<Vec<i64>, sqlx::Error> {
        query!("select distinct (guild_id) from message_status_feeds;")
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
    pub async fn get_disabled_features(&self, db_pool: &PgPool) -> Vec<GuildFeature> {
        get_guild_disabled_features(db_pool, self.id).await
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

pub async fn get_guild_disabled_features(db_pool: &PgPool, guild_id: i64) -> Vec<GuildFeature> {
    query!(
        "select name from guild_disabled_features where guild_id = $1",
        guild_id
    )
    .fetch_all(db_pool)
    .await
    .unwrap()
    .into_iter()
    .filter_map(|feature| {
        let parsed = feature.name.parse().ok();
        if parsed.is_none() {
            eprintln!(
                "Guild {} has invalid disabled feature {}",
                guild_id, feature.name
            );
        }
        parsed
    })
    .collect()
}
