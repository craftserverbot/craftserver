use std::sync::Arc;

use crate::{
    commands::feed,
    utils::{
        feeds::search_feeds, CommandOptions, CommandOptionsExt, Named, INVALID_AUTOCOMPLETION,
        MISSING_FEED,
    },
};
use async_trait::async_trait;
use craftserver_models::{
    feeds::{
        generic::{Feed, FeedReference},
        sidebar::SidebarFeed,
        FeedInfo,
    },
    GuildItemModel, IdModel,
};
use craftserver_utils::{AsI64, AsU64};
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

use super::CommandResponse;
use crate::{
    commands::{AutocompleteResponse, Subcommand},
    Bot,
};

const NAME: &str = "sidebar-feed";

pub struct FeedDeleteSidebarFeedCommand {
    pub bot: Arc<Bot>,
}

impl Named for FeedDeleteSidebarFeedCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl Subcommand for FeedDeleteSidebarFeedCommand {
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
            .description("Delete a sidebar-style status feed in a channel")
            .create_sub_option(|option| {
                option
                    .name("feed")
                    .description("The feed that will be deleted")
                    .kind(CommandOptionType::String)
                    .required(true)
                    .set_autocomplete(true)
            })
            .create_sub_option(|option| {
                option
                    .name("preserve-channel")
                    .description("Whether or not to keep the voice channel itself")
                    .kind(CommandOptionType::Boolean)
            })
    }

    async fn run<'a>(
        &self,
        ctx: &Context,
        _interaction: &'a ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        let Ok(feed_ref) = options
            .get_from_str::<FeedReference>("feed")
            .transpose()
            .unwrap()
        else {
            return Some(INVALID_AUTOCOMPLETION.into());
        };
        let Ok(feed) = feed_ref.fetch(&self.bot.db_pool).await else {
            return Some(MISSING_FEED.into());
        };
        let preserve_channel = options.get_bool("preserve-channel").unwrap_or(false);

        feed.delete(&self.bot.db_pool).await.unwrap();
        if !preserve_channel {
            _ = ctx.http.delete_channel(feed.channel_id().to_u64()).await;
        }

        Some(":wastebasket: Deleted a sidebar-style feed.".into())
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

            let all_feeds = SidebarFeed::all_in_guild(server_id, &self.bot.db_pool)
                .await
                .expect("failed to fetch edit feeds")
                .into_iter()
                .map(Feed::from)
                .collect();

            return Some(search_feeds(search, all_feeds, ctx).await);
        }

        None
    }
}
