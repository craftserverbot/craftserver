use sqlx::{query, query_as, PgPool};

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
