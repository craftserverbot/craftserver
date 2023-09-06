use std::collections::HashSet;

use async_trait::async_trait;
use craftserver_utils::{AsI32, AsU16};
use futures::{stream::BoxStream, StreamExt, TryStreamExt};
use sqlx::{query, query_as, PgPool};
use strum_macros::{EnumIter, EnumMessage, EnumString, IntoStaticStr};

use super::{AddressPortModel, FeedInfo};
use crate::{GuildItemModel, IdModel};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, sqlx::Type, EnumIter, EnumString, EnumMessage, IntoStaticStr,
)]
#[strum(serialize_all = "snake_case")]
#[sqlx(type_name = "sidebar_feed_component", rename_all = "snake_case")]
pub enum SidebarFeedComponent {
    /// The number of players currently online
    #[strum(message = "Player count")]
    PlayerCount,
    /// The number of players currently online compared to the player limit
    #[strum(message = "Player count / limit")]
    PlayerCountAndLimit,
    /// Whether the server is online or not
    #[strum(message = "Online status")]
    IsOnline,
    /// The latency of the server in milliseconds
    #[strum(message = "Ping latency")]
    PingLatency,
}

#[derive(Debug, Clone)]
pub struct SidebarFeed {
    pub id: i32,
    pub ip: String,
    pub port: i32,
    pub channel_id: i64,
    pub guild_id: i64,
    pub component: SidebarFeedComponent,
    pub last_data_hash: Option<String>,
    pub is_bedrock: bool,
}

#[async_trait]
impl IdModel for SidebarFeed {
    type DbPool = PgPool;

    async fn get(id: i32, db_pool: &Self::DbPool) -> sqlx::Result<Self> {
        // sqlx can't handle enums at compile time so we have to manually cast it 🫡
        query_as!(
            Self,
            "select id, ip, port, channel_id, guild_id, last_data_hash, is_bedrock, \
            component as \"component: SidebarFeedComponent\" from sidebar_feeds where id = $1;",
            id
        )
        .fetch_one(db_pool)
        .await
    }

    async fn delete_id(id: i32, guild_id: i64, db_pool: &Self::DbPool) -> sqlx::Result<bool> {
        let res = query!(
            "delete from sidebar_feeds where id = $1 and guild_id = $2;",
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
impl GuildItemModel for SidebarFeed {
    async fn all_in_guild(guild_id: i64, db_pool: &Self::DbPool) -> sqlx::Result<Vec<Self>> {
        query_as!(
            Self,
            "select id, ip, port, channel_id, guild_id, last_data_hash, is_bedrock, \
            component as \"component: SidebarFeedComponent\" from sidebar_feeds where guild_id = $1;",
            guild_id
        )
        .fetch_all(db_pool)
        .await
    }

    async fn all_ids_in_guild(guild_id: i64, db_pool: &Self::DbPool) -> sqlx::Result<Vec<i32>> {
        let records = query!(
            "select id from sidebar_feeds where guild_id = $1;",
            guild_id
        )
        .fetch_all(db_pool)
        .await?;
        Ok(records.into_iter().map(|row| row.id).collect())
    }

    async fn all_guilds(db_pool: &Self::DbPool) -> sqlx::Result<HashSet<i64>> {
        query!("select distinct (guild_id) from sidebar_feeds;")
            .fetch_all(db_pool)
            .await
            .map(|rows| rows.into_iter().map(|row| row.guild_id).collect())
    }
}

impl AddressPortModel for SidebarFeed {
    fn all_addresses_and_ports(
        bedrock: bool,
        db_pool: &Self::DbPool,
    ) -> BoxStream<'_, sqlx::Result<(String, u16)>> {
        query!(
            "SELECT ip, port, COUNT(*) AS popularity \
            FROM sidebar_feeds \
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
            "select id, ip, port, channel_id, guild_id, last_data_hash, is_bedrock, \
            component as \"component: SidebarFeedComponent\"  from sidebar_feeds where ip = $1 and port = $2 and is_bedrock = $3;",
            address.0,
            address.1.to_i32(),
            bedrock,
        )
        .fetch(db_pool)
    }
}

#[async_trait]
impl FeedInfo for SidebarFeed {
    fn host(&self) -> &str {
        &self.ip
    }

    fn port(&self) -> i32 {
        self.port
    }

    fn webhook_id(&self) -> Option<i64> {
        None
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
        false
    }

    fn table_name(&self) -> &'static str {
        "sidebar_feeds"
    }

    fn is_bedrock(&self) -> bool {
        self.is_bedrock
    }
}
