use std::sync::Arc;

use crate::utils::{
    feeds::search_feeds, CommandOptions, CommandOptionsExt, Named, INVALID_AUTOCOMPLETION,
    MISSING_FEED,
};
use async_trait::async_trait;
use craftserver_models::{
    feeds::{
        generic::{Feed, FeedReference},
        standard::StandardFeed,
        FeedInfo,
    },
    GuildItemModel, IdModel,
};
use craftserver_utils::AsI64;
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
        let Ok(feed_ref) = options
            .get_from_str::<FeedReference>("feed")
            .transpose()
            .unwrap()
        else {
            return Some(INVALID_AUTOCOMPLETION.into());
        };

        let server_id = interaction
            .guild_id
            .expect("must be run in a server")
            .0
            .to_i64();

        let deleted = StandardFeed::delete_id(feed_ref.id, server_id, &self.bot.db_pool)
            .await
            .unwrap();

        Some(
            if deleted {
                ":wastebasket: Deleted a standard-style feed."
            } else {
                MISSING_FEED
            }
            .into(),
        )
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

            return Some(search_feeds(search, all_feeds, ctx).await);
        }

        None
    }
}
