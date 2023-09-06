//! This module provides structs for working with multiple types of feeds at once.

use std::{collections::HashSet, fmt::Display, str::FromStr};

use async_trait::async_trait;
use craftserver_utils::AsU16;
use futures::{stream::BoxStream, StreamExt, TryStreamExt};
use serde::{Deserialize, Serialize};
use sqlx::{query, PgPool};

use super::{
    edit::EditFeed, sidebar::SidebarFeed, standard::StandardFeed, AddressPortModel, FeedInfo,
};
use crate::{GuildItemModel, IdModel};

/// Feeds are server status messages that automatically update.
/// There are two types of feeds, standard and edit, which have different methods
/// of publishing status updates. This enum allows for both types of feeds to be
/// handled in the same way.
#[derive(Debug)]
pub enum Feed {
    Standard(StandardFeed),
    Edit(EditFeed),
    Sidebar(SidebarFeed),
}

macro_rules! combine_feed_vecs {
    (standard = $standard:expr, edit = $edit:expr, sidebar = $sidebar:expr $(,)*) => {{
        let mut feeds = Vec::with_capacity($standard.len() + $edit.len() + $sidebar.len());
        feeds.extend($standard.into_iter().map(Self::Standard));
        feeds.extend($edit.into_iter().map(Self::Edit));
        feeds.extend($sidebar.into_iter().map(Self::Sidebar));

        feeds
    }};
}

impl Feed {
    /// Fetches all feeds from a guild that use messages to convey status (not sidebar feeds).
    pub async fn message_feeds_in_guild(
        guild_id: i64,
        db_pool: &PgPool,
    ) -> sqlx::Result<Vec<Self>> {
        let (standard_feeds, edit_feeds) = tokio::try_join!(
            StandardFeed::all_in_guild(guild_id, db_pool),
            EditFeed::all_in_guild(guild_id, db_pool),
        )?;

        Ok(combine_feed_vecs!(
            standard = standard_feeds,
            edit = edit_feeds,
            sidebar = Vec::<SidebarFeed>::new(),
        ))
    }
}

#[async_trait]
impl IdModel for Feed {
    type DbPool = PgPool;

    async fn get(id: i32, db_pool: &Self::DbPool) -> sqlx::Result<Self> {
        // possible optimization hotspot
        let (standard_feed, edit_feed, sidebar_feed) = tokio::join!(
            StandardFeed::get(id, db_pool),
            EditFeed::get(id, db_pool),
            SidebarFeed::get(id, db_pool),
        );

        if let Ok(standard_feed) = standard_feed {
            Ok(Self::Standard(standard_feed))
        } else if let Ok(edit_feed) = edit_feed {
            Ok(Self::Edit(edit_feed))
        } else if let Ok(sidebar_feed) = sidebar_feed {
            Ok(Self::Sidebar(sidebar_feed))
        } else {
            Err(sqlx::Error::RowNotFound)
        }
    }

    async fn delete_id(id: i32, db_pool: &Self::DbPool) -> sqlx::Result<()> {
        let (standard_feed, edit_feed, sidebar_feed) = tokio::join!(
            StandardFeed::delete_id(id, db_pool),
            EditFeed::delete_id(id, db_pool),
            SidebarFeed::delete_id(id, db_pool),
        );

        if standard_feed.is_ok() || edit_feed.is_ok() || sidebar_feed.is_ok() {
            Ok(())
        } else {
            Err(sqlx::Error::RowNotFound)
        }
    }

    async fn delete(&self, db_pool: &Self::DbPool) -> sqlx::Result<()> {
        match self {
            Self::Standard(feed) => feed.delete(db_pool).await,
            Self::Edit(feed) => feed.delete(db_pool).await,
            Self::Sidebar(feed) => feed.delete(db_pool).await,
        }
    }
}

#[async_trait]
impl GuildItemModel for Feed {
    /// Fetches all feeds from a guild, regardless of type.
    async fn all_in_guild(guild_id: i64, db_pool: &Self::DbPool) -> sqlx::Result<Vec<Self>> {
        let (standard_feeds, edit_feeds, sidebar_feeds) = tokio::try_join!(
            StandardFeed::all_in_guild(guild_id, db_pool),
            EditFeed::all_in_guild(guild_id, db_pool),
            SidebarFeed::all_in_guild(guild_id, db_pool),
        )?;

        Ok(combine_feed_vecs!(
            standard = standard_feeds,
            edit = edit_feeds,
            sidebar = sidebar_feeds,
        ))
    }

    async fn all_ids_in_guild(guild_id: i64, db_pool: &Self::DbPool) -> sqlx::Result<Vec<i32>> {
        let (mut standard_feeds, mut edit_feeds, mut sidebar_feeds) = tokio::try_join!(
            StandardFeed::all_ids_in_guild(guild_id, db_pool),
            EditFeed::all_ids_in_guild(guild_id, db_pool),
            SidebarFeed::all_ids_in_guild(guild_id, db_pool),
        )?;

        standard_feeds.append(&mut edit_feeds);
        standard_feeds.append(&mut sidebar_feeds);

        Ok(standard_feeds)
    }

    async fn all_guilds(db_pool: &Self::DbPool) -> sqlx::Result<HashSet<i64>> {
        let (mut standard_guilds, edit_guilds, sidebar_guilds) = tokio::try_join!(
            StandardFeed::all_guilds(db_pool),
            EditFeed::all_guilds(db_pool),
            SidebarFeed::all_guilds(db_pool),
        )?;

        standard_guilds.extend(edit_guilds);
        standard_guilds.extend(sidebar_guilds);

        Ok(standard_guilds)
    }
}

impl AddressPortModel for Feed {
    fn all_addresses_and_ports(
        bedrock: bool,
        db_pool: &Self::DbPool,
    ) -> BoxStream<'_, sqlx::Result<(String, u16)>> {
        query!(
            "SELECT ip as \"ip!\", port as \"port!\", COUNT(*) AS popularity \
            FROM (\
              SELECT ip, port FROM standard_feeds WHERE is_bedrock = $1 \
              UNION ALL \
              SELECT ip, port FROM edit_feeds WHERE is_bedrock = $1 \
              UNION ALL \
              SELECT ip, port FROM sidebar_feeds WHERE is_bedrock = $1 \
            ) AS combined_tables \
            GROUP BY ip, port \
            ORDER BY popularity DESC;",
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
        let standard_feeds = StandardFeed::all_with_address(bedrock, address.clone(), db_pool);
        let edit_feeds = EditFeed::all_with_address(bedrock, address.clone(), db_pool);
        let sidebar_feeds = SidebarFeed::all_with_address(bedrock, address, db_pool);

        standard_feeds
            .map_ok(Self::Standard)
            .chain(edit_feeds.map_ok(Self::Edit))
            .chain(sidebar_feeds.map_ok(Self::Sidebar))
            .boxed()
    }
}

impl From<StandardFeed> for Feed {
    fn from(feed: StandardFeed) -> Self {
        Feed::Standard(feed)
    }
}

impl From<EditFeed> for Feed {
    fn from(feed: EditFeed) -> Self {
        Feed::Edit(feed)
    }
}

impl From<SidebarFeed> for Feed {
    fn from(feed: SidebarFeed) -> Self {
        Feed::Sidebar(feed)
    }
}

#[async_trait]
impl FeedInfo for Feed {
    fn id(&self) -> i32 {
        match self {
            Self::Standard(feed) => feed.id,
            Self::Edit(feed) => feed.id,
            Self::Sidebar(feed) => feed.id,
        }
    }

    fn channel_id(&self) -> i64 {
        match self {
            Self::Standard(feed) => feed.channel_id,
            Self::Edit(feed) => feed.channel_id,
            Self::Sidebar(feed) => feed.channel_id,
        }
    }

    fn guild_id(&self) -> i64 {
        match self {
            Self::Standard(feed) => feed.guild_id,
            Self::Edit(feed) => feed.guild_id,
            Self::Sidebar(feed) => feed.guild_id,
        }
    }

    fn host(&self) -> &str {
        match self {
            Self::Standard(feed) => &feed.ip,
            Self::Edit(feed) => &feed.ip,
            Self::Sidebar(feed) => &feed.ip,
        }
    }

    fn port(&self) -> i32 {
        match self {
            Self::Standard(feed) => feed.port,
            Self::Edit(feed) => feed.port,
            Self::Sidebar(feed) => feed.port,
        }
    }

    fn webhook_id(&self) -> Option<i64> {
        match self {
            Self::Standard(feed) => feed.webhook_id,
            Self::Edit(feed) => feed.webhook_id,
            Self::Sidebar(feed) => feed.webhook_id(),
        }
    }

    fn uses_messages(&self) -> bool {
        match self {
            Self::Standard(_) => true,
            Self::Edit(_) => true,
            Self::Sidebar(_) => false,
        }
    }

    fn table_name(&self) -> &'static str {
        match self {
            Self::Standard(feed) => feed.table_name(),
            Self::Edit(feed) => feed.table_name(),
            Self::Sidebar(feed) => feed.table_name(),
        }
    }

    fn is_bedrock(&self) -> bool {
        match self {
            Self::Standard(feed) => feed.is_bedrock(),
            Self::Edit(feed) => feed.is_bedrock(),
            Self::Sidebar(feed) => feed.is_bedrock(),
        }
    }
}

#[derive(Serialize, Deserialize, Debug)]
pub enum FeedReferenceVariant {
    Standard,
    Edit,
    Sidebar,
}

/// Serializable struct for all the info required to fetch a feed.
#[derive(Serialize, Deserialize, Debug)]
pub struct FeedReference {
    pub id: i32,
    pub variant: FeedReferenceVariant,
}

impl FeedReference {
    pub async fn fetch(&self, db_pool: &PgPool) -> sqlx::Result<Feed> {
        Ok(match self.variant {
            FeedReferenceVariant::Edit => Feed::Edit(EditFeed::get(self.id, db_pool).await?),
            FeedReferenceVariant::Sidebar => {
                Feed::Sidebar(SidebarFeed::get(self.id, db_pool).await?)
            }
            FeedReferenceVariant::Standard => {
                Feed::Standard(StandardFeed::get(self.id, db_pool).await?)
            }
        })
    }

    pub async fn all_in_guild(guild_id: i64, db_pool: &PgPool) -> sqlx::Result<Vec<Self>> {
        let (standard_feeds, edit_feeds, sidebar_feeds) = tokio::try_join!(
            StandardFeed::all_ids_in_guild(guild_id, db_pool),
            EditFeed::all_ids_in_guild(guild_id, db_pool),
            SidebarFeed::all_ids_in_guild(guild_id, db_pool),
        )?;

        let mut feeds =
            Vec::with_capacity(standard_feeds.len() + edit_feeds.len() + sidebar_feeds.len());
        feeds.extend(standard_feeds.into_iter().map(|id| Self {
            id,
            variant: FeedReferenceVariant::Standard,
        }));
        feeds.extend(edit_feeds.into_iter().map(|id| Self {
            id,
            variant: FeedReferenceVariant::Edit,
        }));
        feeds.extend(sidebar_feeds.into_iter().map(|id| Self {
            id,
            variant: FeedReferenceVariant::Sidebar,
        }));

        Ok(feeds)
    }
}

impl From<Feed> for FeedReference {
    fn from(feed: Feed) -> Self {
        match feed {
            Feed::Standard(feed) => feed.into(),
            Feed::Edit(feed) => feed.into(),
            Feed::Sidebar(feed) => feed.into(),
        }
    }
}

impl From<StandardFeed> for FeedReference {
    fn from(feed: StandardFeed) -> Self {
        Self {
            id: feed.id,
            variant: FeedReferenceVariant::Standard,
        }
    }
}

impl From<EditFeed> for FeedReference {
    fn from(feed: EditFeed) -> Self {
        Self {
            id: feed.id,
            variant: FeedReferenceVariant::Edit,
        }
    }
}

impl From<SidebarFeed> for FeedReference {
    fn from(feed: SidebarFeed) -> Self {
        Self {
            id: feed.id,
            variant: FeedReferenceVariant::Sidebar,
        }
    }
}

impl Display for FeedReference {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let serialized = bincode::serialize(self).unwrap();
        let base91_bytes = base91::slice_encode(&serialized);
        let base91_str = std::str::from_utf8(&base91_bytes).unwrap();
        f.write_str(base91_str)?;
        Ok(())
    }
}

impl FromStr for FeedReference {
    type Err = bincode::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bytes = base91::slice_decode(s.as_bytes());
        bincode::deserialize(&bytes)
    }
}
