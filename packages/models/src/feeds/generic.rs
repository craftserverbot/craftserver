//! This module provides structs for working with multiple types of feeds at once.

use std::{collections::HashSet, fmt::Display, str::FromStr};

use async_trait::async_trait;
use craftserver_utils::AsU16;
use futures::{stream::BoxStream, StreamExt, TryStreamExt};
use serde::{Deserialize, Serialize};
use sqlx::{query, PgPool};

use super::{edit::EditFeed, standard::StandardFeed, AddressPortModel, FeedInfo};
use crate::{GuildItemModel, IdModel};

/// Feeds are server status messages that automatically update.
/// There are two types of feeds, standard and edit, which have different methods
/// of publishing status updates. This enum allows for both types of feeds to be
/// handled in the same way.
pub enum Feed {
    Standard(StandardFeed),
    Edit(EditFeed),
}

macro_rules! combine_feed_vecs {
    (standard = $standard:expr, edit = $edit:expr $(,)*) => {{
        let mut feeds = Vec::with_capacity($standard.len() + $edit.len());
        feeds.extend($standard.into_iter().map(Self::Standard));
        feeds.extend($edit.into_iter().map(Self::Edit));

        feeds
    }};
}

impl Feed {
    pub async fn id_is_edit_feed(id: i32, db_pool: &PgPool) -> sqlx::Result<bool> {
        let res = query!(
            r#"select true as "is_edit_feed!" from edit_feeds where id = $1
            union select false as "is_edit_feed!" from standard_feeds where id = $1;"#,
            id
        )
        .fetch_one(db_pool)
        .await?;
        Ok(res.is_edit_feed)
    }
}

#[async_trait]
impl IdModel for Feed {
    type DbPool = PgPool;

    async fn get(id: i32, db_pool: &Self::DbPool) -> sqlx::Result<Self> {
        let (standard_feed, edit_feed) = tokio::join!(
            async move { StandardFeed::get(id, db_pool).await },
            async move { EditFeed::get(id, db_pool).await }
        );

        if let Ok(standard_feed) = standard_feed {
            Ok(Self::Standard(standard_feed))
        } else if let Ok(edit_feed) = edit_feed {
            Ok(Self::Edit(edit_feed))
        } else {
            Err(sqlx::Error::RowNotFound)
        }
    }
}

#[async_trait]
impl GuildItemModel for Feed {
    /// Fetches all feeds from a guild, regardless of type.
    async fn all_in_guild(guild_id: i64, db_pool: &Self::DbPool) -> sqlx::Result<Vec<Self>> {
        let (standard_feeds, edit_feeds) = tokio::try_join!(
            async move { StandardFeed::all_in_guild(guild_id, db_pool).await },
            async move { EditFeed::all_in_guild(guild_id, db_pool).await }
        )?;

        Ok(combine_feed_vecs!(
            standard = standard_feeds,
            edit = edit_feeds
        ))
    }

    async fn all_ids_in_guild(guild_id: i64, db_pool: &Self::DbPool) -> sqlx::Result<Vec<i32>> {
        let (mut standard_feeds, mut edit_feeds) = tokio::try_join!(
            async move { StandardFeed::all_ids_in_guild(guild_id, db_pool).await },
            async move { EditFeed::all_ids_in_guild(guild_id, db_pool).await }
        )?;

        standard_feeds.append(&mut edit_feeds);

        Ok(standard_feeds)
    }

    async fn all_guilds(db_pool: &Self::DbPool) -> sqlx::Result<HashSet<i64>> {
        let (mut standard_guilds, edit_guilds) = tokio::try_join!(
            async move { StandardFeed::all_guilds(db_pool).await },
            async move { EditFeed::all_guilds(db_pool).await }
        )?;

        standard_guilds.extend(edit_guilds);

        Ok(standard_guilds)
    }
}

impl AddressPortModel for Feed {
    fn all_addresses_and_ports(
        db_pool: &Self::DbPool,
    ) -> BoxStream<'_, sqlx::Result<(String, u16)>> {
        query!(
            "SELECT ip as \"ip!\", port as \"port!\", COUNT(*) AS popularity \
            FROM (\
              SELECT ip, port FROM standard_feeds \
              UNION ALL \
              SELECT ip, port FROM edit_feeds \
            ) AS combined_tables \
            GROUP BY ip, port \
            ORDER BY popularity DESC;"
        )
        .fetch(db_pool)
        .map_ok(|row| (row.ip, row.port.to_u16()))
        .boxed()
    }
    fn all_with_address(
        address: (String, u16),
        db_pool: &Self::DbPool,
    ) -> BoxStream<'_, sqlx::Result<Self>>
    where
        Self: Sized,
    {
        let standard_feeds = StandardFeed::all_with_address(address.clone(), db_pool);
        let edit_feeds = EditFeed::all_with_address(address, db_pool);

        standard_feeds
            .map_ok(Self::Standard)
            .chain(edit_feeds.map_ok(Self::Edit))
            .boxed()
    }
}

/// Casts all feeds into standard feeds, erasing their original type.
/// This is useful if you want to have all feeds to have the same update
/// logic as standard feeds.
impl From<Feed> for StandardFeed {
    fn from(feed: Feed) -> Self {
        match feed {
            Feed::Standard(feed) => feed,
            Feed::Edit(feed) => feed.into(),
        }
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

#[async_trait]
impl FeedInfo for Feed {
    fn id(&self) -> i32 {
        match self {
            Self::Standard(feed) => feed.id,
            Self::Edit(feed) => feed.id,
        }
    }

    fn channel_id(&self) -> i64 {
        match self {
            Self::Standard(feed) => feed.channel_id,
            Self::Edit(feed) => feed.channel_id,
        }
    }

    fn guild_id(&self) -> i64 {
        match self {
            Self::Standard(feed) => feed.guild_id,
            Self::Edit(feed) => feed.guild_id,
        }
    }

    fn host(&self) -> &str {
        match self {
            Self::Standard(feed) => &feed.ip,
            Self::Edit(feed) => &feed.ip,
        }
    }

    fn port(&self) -> i32 {
        match self {
            Self::Standard(feed) => feed.port,
            Self::Edit(feed) => feed.port,
        }
    }

    fn webhook_id(&self) -> Option<i64> {
        match self {
            Self::Standard(feed) => feed.webhook_id,
            Self::Edit(feed) => feed.webhook_id,
        }
    }
}

/// Serializable struct for all the info required to fetch a feed.
#[derive(Serialize, Deserialize, Debug)]
pub struct FeedReference {
    pub id: i32,
    pub is_edit_feed: bool,
}

impl FeedReference {
    pub async fn fetch(&self, db_pool: &PgPool) -> sqlx::Result<Feed> {
        Ok(if self.is_edit_feed {
            Feed::Edit(EditFeed::get(self.id, db_pool).await?)
        } else {
            Feed::Standard(StandardFeed::get(self.id, db_pool).await?)
        })
    }

    pub async fn all_in_guild(guild_id: i64, db_pool: &PgPool) -> sqlx::Result<Vec<Self>> {
        let (standard_feeds, edit_feeds) = tokio::try_join!(
            async move { StandardFeed::all_ids_in_guild(guild_id, db_pool).await },
            async move { EditFeed::all_ids_in_guild(guild_id, db_pool).await }
        )?;

        let mut feeds = Vec::with_capacity(standard_feeds.len() + edit_feeds.len());
        feeds.extend(standard_feeds.into_iter().map(|id| Self {
            id,
            is_edit_feed: false,
        }));
        feeds.extend(edit_feeds.into_iter().map(|id| Self {
            id,
            is_edit_feed: true,
        }));

        Ok(feeds)
    }
}

impl From<Feed> for FeedReference {
    fn from(feed: Feed) -> Self {
        match feed {
            Feed::Standard(feed) => Self {
                id: feed.id,
                is_edit_feed: false,
            },
            Feed::Edit(feed) => Self {
                id: feed.id,
                is_edit_feed: true,
            },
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
