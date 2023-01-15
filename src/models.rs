use std::str::FromStr;

use sqlx::{query, query_as, PgPool};

use crate::GuildFeature;

#[derive(Debug)]
pub struct UpdateFeed {
    pub feed_id: i32,
    pub ip: String,
    pub port: i32,
    pub channel_id: i64,
    pub guild_id: i64,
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
    pub feed_id: i32,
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
    pub disabled_features: Vec<String>,
}

impl Guild {
    pub async fn all(db_pool: &PgPool) -> Result<Vec<Guild>, sqlx::Error> {
        query_as!(Guild, "select * from guilds;")
            .fetch_all(db_pool)
            .await
    }
    pub async fn all_guilds(db_pool: &PgPool) -> Result<Vec<i64>, sqlx::Error> {
        query!("select distinct (guild_id) from message_status_feeds;")
            .fetch_all(db_pool)
            .await
            .map(|rows| rows.into_iter().map(|row| row.guild_id).collect())
    }
    pub fn get_disabled_features(&self) -> Vec<GuildFeature> {
        self.disabled_features
            .iter()
            .map(|feature| GuildFeature::from_str(feature).expect("invalid feature in database"))
            .collect()
    }
    pub fn set_disabled_features(&mut self, features: &[GuildFeature]) {
        self.disabled_features = features.iter().map(ToString::to_string).collect();
    }
}
