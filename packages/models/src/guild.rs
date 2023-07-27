use sqlx::{query, query_as, PgPool};

#[derive(Debug)]
pub struct Guild {
    pub id: i64,
    pub feed_refresh_mins: i16,
    pub joined_before_verification: bool,
}

impl Guild {
    pub async fn all(db_pool: &PgPool) -> Result<Vec<Guild>, sqlx::Error> {
        query_as!(Guild, "select * from guilds;")
            .fetch_all(db_pool)
            .await
    }
    pub async fn all_ids(db_pool: &PgPool) -> Result<Vec<i64>, sqlx::Error> {
        query!("select id from guilds;")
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
