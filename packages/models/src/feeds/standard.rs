use std::collections::HashSet;

use async_trait::async_trait;
use craftserver_utils::{AsI32, AsU16};
use futures::{stream::BoxStream, StreamExt, TryStreamExt};
use snafu::{Backtrace, Snafu};
use sqlx::{query, query_as, PgPool};

use super::{edit::EditFeed, generic::Feed, AddressPortModel, FeedInfo};
use crate::{GuildItemModel, IdModel};

#[derive(Debug)]
pub struct StandardFeed {
    pub id: i32,
    pub ip: String,
    pub port: i32,
    pub channel_id: i64,
    pub guild_id: i64,
    pub last_data_hash: Option<String>,
    pub webhook_id: Option<i64>,
    pub is_bedrock: bool,
}

#[async_trait]
impl IdModel for StandardFeed {
    type DbPool = PgPool;

    async fn get(id: i32, db_pool: &Self::DbPool) -> sqlx::Result<Self> {
        query_as!(Self, "select * from standard_feeds where id = $1;", id)
            .fetch_one(db_pool)
            .await
    }

    async fn delete_id(id: i32, guild_id: i64, db_pool: &Self::DbPool) -> sqlx::Result<bool> {
        let res = query!(
            "delete from standard_feeds where id = $1 and guild_id = $2;",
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
impl GuildItemModel for StandardFeed {
    async fn all_in_guild(guild_id: i64, db_pool: &Self::DbPool) -> sqlx::Result<Vec<Self>> {
        query_as!(
            Self,
            "select * from standard_feeds where guild_id = $1;",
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
        query!("select distinct (guild_id) from standard_feeds;")
            .fetch_all(db_pool)
            .await
            .map(|rows| rows.into_iter().map(|row| row.guild_id).collect())
    }
}

impl From<EditFeed> for StandardFeed {
    fn from(value: EditFeed) -> Self {
        Self {
            id: value.id,
            channel_id: value.channel_id,
            guild_id: value.guild_id,
            ip: value.ip,
            last_data_hash: None,
            port: value.port,
            webhook_id: value.webhook_id,
            is_bedrock: value.is_bedrock,
        }
    }
}

impl AddressPortModel for StandardFeed {
    fn all_addresses_and_ports(
        bedrock: bool,
        db_pool: &Self::DbPool,
    ) -> BoxStream<'_, sqlx::Result<(String, u16)>> {
        query!(
            "SELECT ip, port, COUNT(*) AS popularity \
            FROM standard_feeds \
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
            "select * from standard_feeds where ip = $1 and port = $2 and is_bedrock = $3;",
            address.0,
            address.1.to_i32(),
            bedrock,
        )
        .fetch(db_pool)
    }
}

#[derive(Debug, Snafu)]
#[snafu(display("Cannot cast to a standard feed because the underlying type does not use Discord messages to convey status."))]
pub struct DoesNotUseMessagesError {
    feed: Feed,
    backtrace: Backtrace,
}

impl TryFrom<Feed> for StandardFeed {
    type Error = DoesNotUseMessagesError;

    fn try_from(value: Feed) -> Result<Self, Self::Error> {
        match value {
            Feed::Standard(feed) => Ok(feed),
            Feed::Edit(feed) => Ok(feed.into()),
            Feed::Sidebar(feed) => Err(DoesNotUseMessagesSnafu { feed }.build()),
        }
    }
}

#[async_trait]
impl FeedInfo for StandardFeed {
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
        "standard_feeds"
    }

    fn is_bedrock(&self) -> bool {
        self.is_bedrock
    }
}
