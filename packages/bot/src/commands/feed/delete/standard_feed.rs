use std::{str::FromStr, sync::Arc};

use async_trait::async_trait;
use craftserver::{
    utils::feeds::{search_feeds, FeedReferenceExt},
    CommandOptions, Named,
};
use craftserver_models::{
    feeds::{
        generic::{Feed, FeedReference},
        standard::StandardFeed,
        FeedInfo,
    },
    GuildItemModel,
};
use serenity::{
    builder::CreateApplicationCommandOption,
    model::prelude::{
        command::CommandOptionType,
        interaction::{
            application_command::ApplicationCommandInteraction,
            autocomplete::AutocompleteInteraction,
        },
    },
    prelude::Context,
};
use sqlx::query;

use super::CommandResponse;
use crate::{
    commands::{AutocompleteResponse, Subcommand},
    Bot,
};

const NAME: &str = "standard-feed";

pub struct FeedDeleteStandardFeedCommand {
    pub bot: Arc<Bot>,
}

impl Named for FeedDeleteStandardFeedCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl Subcommand for FeedDeleteStandardFeedCommand {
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
            .description("Delete a standard-style status feed in a channel")
            .create_sub_option(|option| {
                option
                    .name("feed")
                    .description("The feed that will be deleted")
                    .kind(CommandOptionType::String)
                    .required(true)
                    .set_autocomplete(true)
            })
    }

    async fn run<'a>(
        &self,
        _ctx: &Context,
        interaction: &'a ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        let Ok(feed_ref) = FeedReference::parse_option(options["feed"]) else {
            return Some(":thinking: Please select a feed using the autocomplete menu".into());
        };
        let Ok(feed) = feed_ref.fetch(&self.bot.db_pool).await else {
            return Some(":x: This feed no longer exists".into());
        };

        let address_string = feed.address_string();

        let server_id: i64 = interaction
            .guild_id
            .expect("must be run in a server")
            .0
            .try_into()
            .expect("id too big to store");

        let query_result = query!(
            "delete from standard_feeds where ip = $1 and port = $2 and channel_id = $3 and guild_id = $4;",
            feed.host(),
            feed.port(),
            feed.channel_id(),
            server_id
        )
        .execute(&self.bot.db_pool)
        .await;

        match query_result {
            Err(err) => {
                eprintln!("Failed to delete channel feed: {err}");
                Some(CommandResponse::Message(Box::new(move |message| {
                    message.content(
                        "Your feed couldn't be deleted. Report this in the support server if it continues."
                            .to_string(),
                    )
                })))
            }
            Ok(query_result) => {
                println!("Deleted status feed for {address_string}");

                Some(CommandResponse::Message(Box::new(move |message| {
                    message.content(if query_result.rows_affected() == 0 {
                        format!(
                        ":x: Couldn't find any standard-style feed for `{}` in <#{}>. Use `/feed list` to view available feeds.",
                        &address_string, feed.channel_id()
                    )
                    } else {format!(
                        ":wastebasket: Deleted a standard-style feed for `{}` in <#{}>",
                        &address_string, feed.channel_id()
                    ) })
                })))
            }
        }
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

            let server_id: i64 = interaction
                .guild_id
                .expect("must be run in a server")
                .0
                .try_into()
                .expect("id too big to store");

            let all_feeds = StandardFeed::all_in_guild(server_id, &self.bot.db_pool)
                .await
                .expect("failed to fetch standard feeds")
                .into_iter()
                .map(Feed::from)
                .collect();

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
