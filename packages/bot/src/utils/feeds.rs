//! Utilities for interacting with feeds, including searching for feeds and creating display names.

use std::{collections::HashMap, hash::Hash, str::FromStr, time::Duration};

use async_trait::async_trait;
use craftserver_models::feeds::{
    edit::EditFeed,
    generic::{Feed, FeedReference},
    sidebar::SidebarFeed,
    standard::StandardFeed,
    FeedInfo,
};
use craftserver_utils::AsU64;
use futures::future::join_all;
use ngrammatic::CorpusBuilder;
use serde::Deserialize;
use serde_json::{json, Value};
use serenity::{
    builder::CreateAutocompleteResponse,
    http::{Http, StatusCode},
    model::prelude::{interaction::application_command::CommandDataOption, *},
    prelude::*,
};
use snafu::{Backtrace, Snafu};
use sqlx::PgPool;

use crate::commands::AutocompleteResponse;

use self::{
    embed::FeedEmbed, feed_info::FeedInfoExt, hash::HashedFeed, sidebar::SidebarFeedComponentExt,
};

pub mod embed;
pub mod feed_info;
pub mod hash;
pub mod sidebar;

pub const PING_TIMEOUT: Duration = Duration::from_secs(5);
pub const BEDROCK_RETRY_TIMEOUT: Duration = Duration::from_secs(1);
pub const BEDROCK_RETRIES: u64 = 3;
pub const JAVA_PORT: u16 = 25565;
pub const BEDROCK_PORT: u16 = 19132;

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
impl RunnableFeed for SidebarFeed {
    async fn update(
        &self,
        embed: &FeedEmbed,
        http: &Http,
        db_pool: &PgPool,
        force_update: bool,
    ) -> serenity::Result<Option<Message>> {
        let new_channel_name = self.component.display(embed);
        let should_update = self
            .check_hash(
                db_pool,
                force_update,
                Box::new(|hasher| new_channel_name.hash(hasher)),
            )
            .await;
        if should_update {
            http.edit_channel(
                self.channel_id.to_u64(),
                json!({
                    "name": new_channel_name,
                })
                .as_object()
                .unwrap(),
                Some(&format!("Status feed for {}", self.address_string())),
            )
            .await?;
        }

        Ok(None)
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
            Self::Sidebar(feed) => feed.update(embed, http, db_pool, force_update).await,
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

#[must_use]
pub async fn search_feeds(
    search: String,
    feed_list: Vec<impl FeedInfo + Into<FeedReference> + 'static>,
    ctx: &Context,
) -> AutocompleteResponse {
    let feed_display_tasks = feed_list.into_iter().map(|feed| {
        let ctx = ctx.clone();
        tokio::spawn(async move {
            let display_name = feed.display_name(ctx).await;
            let serialized = bincode::serialize(&feed.into()).unwrap();
            let encoded = String::from_utf8(base91::slice_encode(&serialized)).unwrap();

            (display_name, encoded)
        })
    });

    let mut feed_map: HashMap<String, String> = join_all(feed_display_tasks)
        .await
        .into_iter()
        .map(Result::unwrap)
        .collect();

    let filtered_feeds = if search.is_empty() {
        // running a fuzzy search here would remove all the names
        feed_map
    } else {
        let corpus = CorpusBuilder::new().fill(feed_map.keys()).finish();
        let search_results = corpus.search(&search, 0.0);

        search_results
            .into_iter()
            .map(|search_result| feed_map.remove_entry(&search_result.text).unwrap())
            .collect()
    };

    Box::new(|completion: &mut CreateAutocompleteResponse| {
        completion.set_choices(Value::Array(
            filtered_feeds
                .into_iter()
                .map(|(name, value)| {
                    json!({
                        "name": name,
                        "value": value,
                    })
                })
                .collect(),
        ))
    })
}

pub fn deserialize_bincode<T>(data: &str) -> bincode::Result<T>
where
    T: for<'de> Deserialize<'de>,
{
    let binary = base91::slice_decode(data.as_bytes());
    bincode::deserialize(&binary)
}
