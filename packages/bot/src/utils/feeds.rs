//! Utilities for interacting with feeds, including searching for feeds and creating display names.

use std::{collections::HashMap, hash::Hash, str::FromStr, time::Duration};

use async_trait::async_trait;
use craftserver_models::feeds::{
    edit::EditFeed,
    generic::{Feed, FeedReference},
    standard::StandardFeed,
    FeedInfo,
};
use craftserver_utils::AsU64;
use futures::future::join_all;
use ngrammatic::CorpusBuilder;
use serde::Deserialize;
use serenity::{
    http::{Http, StatusCode},
    model::prelude::{interaction::application_command::CommandDataOption, *},
    prelude::*,
};
use snafu::{Backtrace, Snafu};
use sqlx::PgPool;

use self::{embed::FeedEmbed, feed_info::FeedInfoExt, standard::StandardFeedExt};

pub mod embed;
pub mod feed_info;
pub mod sidebar;
pub mod standard;

pub const PING_TIMEOUT: Duration = Duration::from_secs(5);

#[async_trait]
pub trait RunnableFeed: FeedInfo {
    /// Update the status feed.
    ///
    /// # Arguments
    ///
    /// * `force_update` - If enabled, it is guaranteed that changes will be made to the feed on Discord's end
    ///
    /// # Returns
    ///
    /// If this is a standard feed and a message was sent (either due to the last status being different
    /// or `force_update` being enabled), returns the message.
    async fn update(
        &self,
        embed: &FeedEmbed,
        http: &Http,
        db_pool: &PgPool,
        force_update: bool,
    ) -> serenity::Result<Option<Message>>;
}

#[async_trait]
impl RunnableFeed for StandardFeed {
    async fn update(
        &self,
        embed: &FeedEmbed,
        http: &Http,
        db_pool: &PgPool,
        force_update: bool,
    ) -> serenity::Result<Option<Message>> {
        let should_update = self
            .check_hash(
                db_pool,
                force_update,
                Box::new(|hasher| embed.variant.hash(hasher)),
            )
            .await;

        if !should_update {
            return Ok(None);
        }

        let message = match self.webhook_id {
            Some(webhook_id) => {
                embed
                    .webhook(http.as_ref(), webhook_id.to_u64(), None)
                    .await?
            }
            None => embed.message(http, self.channel_id.to_u64().into()).await?,
        };

        Ok(Some(message))
    }
}

#[async_trait]
impl RunnableFeed for EditFeed {
    /// Edit the status message with the ping info.
    ///
    /// Skips any last-seen-status checks because editing a message won't spam the channel,
    /// create unreads, etc.
    ///
    /// If the message is known to be deleted, this is a no-op.
    ///
    /// # Arguments
    ///
    /// * `db_pool` - Used to set [`EditFeed::message_id`] to `None` if the message was deleted
    async fn update(
        &self,
        embed: &FeedEmbed,
        http: &Http,
        db_pool: &PgPool,
        _force_update: bool,
    ) -> serenity::Result<Option<Message>> {
        const MSG_DELETED: serenity::Error =
            serenity::Error::Other("The status message has been deleted");
        let Some(message_id) = self.message_id else {
            return Err(MSG_DELETED);
        };

        let res = match self.webhook_id {
            Some(webhook_id) => {
                embed
                    .webhook_edit(
                        http.as_ref(),
                        webhook_id.to_u64(),
                        message_id.to_u64(),
                        None,
                    )
                    .await
            }
            None => embed
                .message_edit(http, self.channel_id.to_u64().into(), message_id.to_u64())
                .await
                .map(|_| ()),
        };

        if let Err(serenity::Error::Http(err)) = &res {
            if let HttpError::UnsuccessfulRequest(res) = &**err {
                if res.status_code == StatusCode::NOT_FOUND {
                    let res = sqlx::query!(
                        "update edit_feeds set message_id = null where channel_id = $1 and message_id = $2;",
                        self.channel_id,
                        message_id
                    )
                    .execute(db_pool).await;

                    if let Err(err) = res {
                        sentry::capture_error(&err);
                    }

                    return Err(MSG_DELETED);
                }
            }
        }

        res.map(|_| None)
    }
}

#[async_trait]
impl RunnableFeed for Feed {
    async fn update(
        &self,
        embed: &FeedEmbed,
        http: &Http,
        db_pool: &PgPool,
        force_update: bool,
    ) -> serenity::Result<Option<Message>> {
        match self {
            Self::Standard(feed) => feed.update(embed, http, db_pool, force_update).await,
            Self::Edit(feed) => feed.update(embed, http, db_pool, force_update).await,
            Self::Sidebar(feed) => unimplemented!("Sidebar feeds are not yet implemented"),
        }
    }
}

#[derive(Debug, Snafu)]
pub enum ParseFeedReferenceError {
    #[snafu(
        display("Source was not a valid encoded feed: {source}"),
        context(false)
    )]
    Bincode { source: bincode::Error },
    #[snafu(display("Invalid command option structure: {message}"))]
    Structure {
        backtrace: Backtrace,
        message: String,
    },
}

pub trait FeedReferenceExt: Sized {
    fn parse_option(option: &CommandDataOption) -> Result<Self, ParseFeedReferenceError>;
}

impl FeedReferenceExt for FeedReference {
    fn parse_option(option: &CommandDataOption) -> Result<Self, ParseFeedReferenceError> {
        let data = option
            .value
            .as_ref()
            .ok_or_else(|| {
                StructureSnafu {
                    message: "Missing value",
                }
                .build()
            })?
            .as_str()
            .ok_or_else(|| {
                StructureSnafu {
                    message: "Not a string",
                }
                .build()
            })?;

        Ok(FeedReference::from_str(data)?)
    }
}

pub async fn search_feeds(
    search: String,
    feed_list: Vec<Feed>,
    ctx: &Context,
) -> Vec<(String, String)> {
    // first we map each feed to their human-readable name and unique ID
    let feeds = feed_list.into_iter().map(|feed| {
        let ctx = ctx.clone();
        tokio::spawn(async move {
            let name = feed.display_name(ctx).await;
            let serialized = bincode::serialize(&FeedReference::from(feed)).unwrap();
            let ref_string = String::from_utf8(base91::slice_encode(&serialized)).unwrap();

            (name, ref_string)
        })
    });

    // wait for each task to finish processing
    // also convert to hashmap for easy lookup after the fuzzy search
    let mut feeds = join_all(feeds)
        .await
        .into_iter()
        .map(Result::unwrap)
        .collect::<HashMap<_, _>>();

    // now we run a fuzzy search to rank each human-readable name
    let search_results = if search.is_empty() {
        // if the user hasn't typed anything yet
        // we provide them with an overview of all feeds
        feeds.keys().cloned().collect::<Vec<_>>()
    } else {
        // otherwise we generate a search index and run a fuzzy search
        let mut corpus = CorpusBuilder::new().finish();

        for name in feeds.keys() {
            corpus.add_text(name);
        }

        corpus
            // 0 threshold means we get as many results as possible
            .search(&search, 0.0)
            .into_iter()
            .map(|result| result.text)
            .collect::<Vec<_>>()
    };

    // finally we can use our hashmap from earlier to get the unique ID back
    search_results
        .into_iter()
        .map(|name| {
            let id = feeds.remove(&name).unwrap();
            (name, id)
        })
        .collect()
}

pub fn deserialize_bincode<T>(data: &str) -> bincode::Result<T>
where
    T: for<'de> Deserialize<'de>,
{
    let binary = base91::slice_decode(data.as_bytes());
    bincode::deserialize(&binary)
}
