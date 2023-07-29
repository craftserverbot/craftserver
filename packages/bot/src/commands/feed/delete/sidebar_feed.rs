use std::sync::Arc;

use async_trait::async_trait;
use craftserver::{
    utils::{feeds::search_feeds, CommandOptionsExt},
    CommandOptions, Named, INVALID_AUTOCOMPLETION, MISSING_FEED,
};
use craftserver_models::{
    feeds::{
        generic::{Feed, FeedReference},
        sidebar::SidebarFeed,
        FeedInfo,
    },
    GuildItemModel,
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
use sqlx::query;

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
        interaction: &'a ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        let Ok(feed_ref) = options.get_from_str::<FeedReference>("feed") else {
            return Some(INVALID_AUTOCOMPLETION.into());
        };
        let Ok(feed) = feed_ref.unwrap().fetch(&self.bot.db_pool).await else {
            return Some(MISSING_FEED.into());
        };
        let preserve_channel = options.get_bool("preserve-channel").unwrap_or(false);

        let server_id = interaction
            .guild_id
            .expect("must be run in a server")
            .0
            .to_i64();

        let query_result = query!(
            "delete from sidebar_feeds where id = $1 and guild_id = $2;",
            feed.id(),
            server_id
        )
        .execute(&self.bot.db_pool)
        .await
        .unwrap();
        assert!(query_result.rows_affected() >= 1);

        if !preserve_channel {
            let ctx = ctx.clone();
            let channel_id = feed.channel_id().to_u64();
            tokio::spawn(async move {
                _ = ctx.http.delete_channel(channel_id).await;
            });
        }

        let address_string = feed.address_string();
        println!("Deleted sidebar feed for {address_string}");
        Some(format!(":wastebasket: Deleted a sidebar feed for `{address_string}`").into())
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
