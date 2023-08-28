use std::sync::Arc;

use async_trait::async_trait;
use craftserver::{
    utils::{
        feeds::{embed::FeedEmbed, search_feeds, RunnableFeed},
        CommandOptionsExt,
    },
    CommandOptions, Named, INVALID_AUTOCOMPLETION, MISSING_FEED,
};
use craftserver_models::{
    feeds::{
        generic::{Feed, FeedReference},
        standard::StandardFeed,
        FeedInfo,
    },
    GuildItemModel,
};
use craftserver_utils::{AsI64, AsU16};
use serenity::{
    builder::CreateApplicationCommandOption,
    http::Http,
    model::prelude::{
        command::CommandOptionType,
        interaction::{
            application_command::ApplicationCommandInteraction,
            autocomplete::AutocompleteInteraction,
        },
        Message,
    },
    prelude::Context,
};
use sqlx::{query, PgPool};

use super::CommandResponse;
use crate::{
    commands::{AutocompleteResponse, Subcommand},
    Bot,
};

const NAME: &str = "resend";

pub struct FeedResendCommand {
    pub bot: Arc<Bot>,
}

impl Named for FeedResendCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl Subcommand for FeedResendCommand {
    fn new(bot: Arc<Bot>) -> Self {
        Self { bot }
    }

    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommandOption,
    ) -> &'a mut CreateApplicationCommandOption {
        command
            .name(NAME)
            .kind(CommandOptionType::SubCommand)
            .description("Send another message for a status feed")
            .create_sub_option(|option| {
                option
                    .name("feed")
                    .description("The status feed that you would like the bot to resend")
                    .kind(CommandOptionType::String)
                    .required(true)
                    .set_autocomplete(true)
            })
    }

    async fn run<'a>(
        &self,
        ctx: &Context,
        interaction: &'a ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        let Ok(feed_ref) = options.get_from_str::<FeedReference>("feed") else {
            return Some(INVALID_AUTOCOMPLETION.into());
        };
        let Ok(feed) = feed_ref.unwrap().fetch(&self.bot.db_pool).await else {
            return Some(MISSING_FEED.into());
        };
        if !feed.uses_messages() {
            return Some(INVALID_AUTOCOMPLETION.into());
        }

        let http = ctx.http.clone();
        let db_pool = self.bot.db_pool.clone();
        let interaction = interaction.clone();
        tokio::spawn(async move {
            let response = resend(&http, db_pool, feed).await.err().unwrap_or_else(|| {
                ":white_check_mark: Sent a new message for this status feed.".to_string()
            });

            interaction
                .create_followup_message(&http, |message| message.content(response))
                .await
                .expect("failed to send followup message");
        });

        Some(CommandResponse::Defer)
    }

    async fn autocomplete<'a>(
        &self,
        ctx: &Context,
        interaction: &'a AutocompleteInteraction,
        options: CommandOptions<'a>,
    ) -> Option<AutocompleteResponse> {
        let feed_option = options.get("feed")?;

        if feed_option.focused {
            let search = feed_option
                .value
                .as_ref()
                .and_then(|value| value.as_str())
                .map(|value| value.to_string())?;

            let guild_id = interaction
                .guild_id
                .expect("must be run in a server")
                .0
                .to_i64();

            let all_feeds = Feed::all_message_feeds_in_guild(guild_id, &self.bot.db_pool)
                .await
                .expect("failed to fetch feeds");

            let search_results = search_feeds(search, all_feeds, ctx).await;

            return Some(Box::new(move |autocomplete| {
                for (name, id) in search_results.into_iter() {
                    autocomplete.add_string_choice(name, id);
                }
                autocomplete
            }));
        }

        None
    }
}

/// Send a new message for the specified feed.
///
/// # Panics
///
/// Panics if the feed is a Sidebar Feed because they don't use messages.
async fn resend(http: &Http, db_pool: PgPool, feed: Feed) -> Result<Option<Message>, String> {
    let embed = FeedEmbed::new_from_address((feed.host().to_owned(), feed.port().to_u16())).await;
    // use the standard-feed logic to always send a new message instead of editing the old one
    let is_edit_feed = matches!(feed, Feed::Edit(_));
    let feed_as_standard = StandardFeed::try_from(feed).unwrap();

    let res = feed_as_standard
        .update(&embed, http, &db_pool, true)
        .await
        .map_err(|err| format!(":x: {err}"));

    if is_edit_feed {
        if let Ok(Some(message)) = &res {
            query!(
                "update edit_feeds set message_id = $1 where id = $2",
                message.id.0.to_i64(),
                feed_as_standard.id
            )
            .execute(&db_pool)
            .await
            .unwrap();
        }
    }

    res
}
