use std::collections::HashSet;

use async_trait::async_trait;
use sqlx::{query, query_as, PgPool};
use strum_macros::{EnumIter, EnumMessage, EnumString, IntoStaticStr};

use super::FeedInfo;
use crate::{GuildItemModel, IdModel};

#[derive(
    Debug, Clone, PartialEq, Eq, sqlx::Type, EnumIter, EnumString, EnumMessage, IntoStaticStr,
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
}

#[async_trait]
impl IdModel for SidebarFeed {
    type DbPool = PgPool;

    async fn get(id: i32, db_pool: &Self::DbPool) -> sqlx::Result<Self> {
        // sqlx can't handle enums at compile time so we have to manually cast it 🫡
        query_as!(
            Self,
            "select id, ip, port, channel_id, guild_id,\
            component as \"component: SidebarFeedComponent\" from sidebar_feeds where id = $1;",
            id
        )
        .fetch_one(db_pool)
        .await
    }
}
#[async_trait]
impl GuildItemModel for SidebarFeed {
    async fn all_in_guild(guild_id: i64, db_pool: &Self::DbPool) -> sqlx::Result<Vec<Self>> {
        query_as!(
            Self,
            "select id, ip, port, channel_id, guild_id,\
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
}
