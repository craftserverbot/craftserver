use std::collections::HashSet;

use async_trait::async_trait;
use craftserver_utils::{AsI32, AsU16};
use futures::{stream::BoxStream, StreamExt, TryStreamExt};
use sqlx::{query, query_as, PgPool};

use super::{AddressPortModel, FeedInfo};
use crate::{GuildItemModel, IdModel};

#[derive(Debug, Clone)]
pub struct EditFeed {
    pub id: i32,
    pub ip: String,
    pub port: i32,
    pub channel_id: i64,
    pub guild_id: i64,
    pub message_id: Option<i64>,
    pub webhook_id: Option<i64>,
    pub is_bedrock: bool,
}

#[async_trait]
impl IdModel for EditFeed {
    type DbPool = PgPool;

    async fn get(id: i32, db_pool: &Self::DbPool) -> sqlx::Result<Self> {
        query_as!(Self, "select * from edit_feeds where id = $1;", id)
            .fetch_one(db_pool)
            .await
    }

    async fn delete_id(id: i32, guild_id: i64, db_pool: &Self::DbPool) -> sqlx::Result<bool> {
        let res = query!(
            "delete from edit_feeds where id = $1 and guild_id = $2;",
            id,
            guild_id
        )
        .execute(db_pool)
        .await?;
        Ok(res.rows_affected() != 0)
    }

    async fn delete(&self, db_pool: &Self::DbPool) -> sqlx::Result<()> {
        Self::delete_id(self.id, self.guild_id, db_pool).await?;
        Ok(())
    }
}

#[async_trait]
impl GuildItemModel for EditFeed {
    async fn all_in_guild(guild_id: i64, db_pool: &Self::DbPool) -> sqlx::Result<Vec<Self>> {
        query_as!(
            Self,
            "select * from edit_feeds where guild_id = $1;",
            guild_id
        )
        .fetch_all(db_pool)
        .await
    }

    async fn all_ids_in_guild(guild_id: i64, db_pool: &Self::DbPool) -> sqlx::Result<Vec<i32>> {
        let records = query!(
            "select id from standard_feeds where guild_id = $1;",
            guild_id
        )
        .fetch_all(db_pool)
        .await?;
        Ok(records.into_iter().map(|row| row.id).collect())
    }

    async fn all_guilds(db_pool: &Self::DbPool) -> sqlx::Result<HashSet<i64>> {
        query!("select distinct (guild_id) from edit_feeds;")
            .fetch_all(db_pool)
            .await
            .map(|rows| rows.into_iter().map(|row| row.guild_id).collect())
    }
}

impl AddressPortModel for EditFeed {
    fn all_addresses_and_ports(
        bedrock: bool,
        db_pool: &Self::DbPool,
    ) -> BoxStream<'_, sqlx::Result<(String, u16)>> {
        query!(
            "SELECT ip, port, COUNT(*) AS popularity \
            FROM edit_feeds \
            WHERE is_bedrock = $1 \
            GROUP BY ip, port \
            ORDER BY popularity DESC;
        ",
            bedrock
        )
        .fetch(db_pool)
        .map_ok(|row| (row.ip, row.port.to_u16()))
        .boxed()
    }
    fn all_with_address(
        bedrock: bool,
        address: (String, u16),
        db_pool: &Self::DbPool,
    ) -> BoxStream<'_, sqlx::Result<Self>>
    where
        Self: Sized,
    {
        query_as!(
            Self,
            "select * from edit_feeds where ip = $1 and port = $2 and is_bedrock = $3;",
            address.0,
            address.1.to_i32(),
            bedrock
        )
        .fetch(db_pool)
    }
}

#[async_trait]
impl FeedInfo for EditFeed {
    fn host(&self) -> &str {
        &self.ip
    }

    fn port(&self) -> i32 {
        self.port
    }

    fn webhook_id(&self) -> Option<i64> {
        self.webhook_id
    }

    fn id(&self) -> i32 {
        self.id
    }

    fn channel_id(&self) -> i64 {
        self.channel_id
    }

    fn guild_id(&self) -> i64 {
        self.guild_id
    }

    fn uses_messages(&self) -> bool {
        true
    }

    fn table_name(&self) -> &'static str {
        "edit_feeds"
    }

    fn is_bedrock(&self) -> bool {
        self.is_bedrock
    }
}
