//! This module provides structs for working with multiple types of feeds at once.

use std::{fmt::Display, str::FromStr};

use serde::{Deserialize, Serialize};
use sqlx::PgPool;

use crate::models::feeds::{EditFeed, StandardFeed};

/// Feeds are server status messages that automatically update.
/// There are two types of feeds, standard and edit, which have different methods
/// of publishing status updates. This enum allows for both types of feeds to be
/// handled in the same way.
pub enum Feed {
    Standard(StandardFeed),
    Edit(EditFeed),
}

impl Feed {
    /// Fetches all feeds from a guild, regardless of type.
    pub async fn all_from_guild(pg_pool: PgPool, guild_id: i64) -> Result<Vec<Self>, sqlx::Error> {
        let (standard_feeds, edit_feeds) = tokio::try_join!(
            {
                let pg_pool = pg_pool.clone();
                async move { StandardFeed::all_from_guild(&pg_pool, guild_id).await }
            },
            async move { EditFeed::all_from_guild(&pg_pool, guild_id).await }
        )?;

        let mut feeds = Vec::with_capacity(standard_feeds.len() + edit_feeds.len());
        feeds.extend(standard_feeds.into_iter().map(Self::Standard));
        feeds.extend(edit_feeds.into_iter().map(Self::Edit));

        Ok(feeds)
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

/// Serializable struct for all the info required to fetch a feed.
#[derive(Serialize, Deserialize, Debug)]
pub struct FeedReference {
    pub id: i32,
    pub is_edit_feed: bool,
}

impl FeedReference {
    pub async fn fetch(&self, db_pool: &PgPool) -> Result<Feed, sqlx::Error> {
        Ok(if self.is_edit_feed {
            Feed::Edit(EditFeed::get(db_pool, self.id).await?)
        } else {
            Feed::Standard(StandardFeed::get(db_pool, self.id).await?)
        })
    }

    pub async fn all_from_guild(pg_pool: PgPool, guild_id: i64) -> Result<Vec<Self>, sqlx::Error> {
        let (standard_feeds, edit_feeds) = tokio::try_join!(
            {
                let pg_pool = pg_pool.clone();
                async move { StandardFeed::all_ids_from_guild(&pg_pool, guild_id).await }
            },
            async move { EditFeed::all_ids_from_guild(&pg_pool, guild_id).await }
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
