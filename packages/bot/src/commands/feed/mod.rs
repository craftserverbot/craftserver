use std::{collections::HashMap, sync::Arc};

use async_trait::async_trait;
use craftserver::{create_command_options, CommandOptions, Named};
use craftserver_models::guild::Guild;
use serenity::{
    builder::CreateApplicationCommand,
    http::Http,
    model::{
        prelude::interaction::{
            application_command::ApplicationCommandInteraction,
            autocomplete::AutocompleteInteraction,
        },
        Permissions,
    },
    prelude::Context,
};
use tokio::task::JoinHandle;

use self::{
    create::FeedCreateCommand, delete::FeedDeleteCommand, delete_all::FeedDeleteAllCommand,
    edit::FeedEditCommand, list::FeedListCommand, resend::FeedResendCommand,
};
use super::{AutocompleteResponse, CommandInfo, CommandResponse, Subcommand};
use crate::Bot;

mod create;
mod delete;
mod delete_all;
mod edit;
mod list;
mod resend;

const NAME: &str = "feed";

pub struct FeedCommand {
    pub bot: Arc<Bot>,
    pub subcommands: HashMap<&'static str, Box<dyn Subcommand>>,
}

impl Named for FeedCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl CommandInfo for FeedCommand {
    fn new(bot: Arc<Bot>) -> Self {
        Self {
            bot: bot.clone(),
            subcommands: Self::get_subcommands(bot),
        }
    }

    fn subcommands(bot: Arc<Bot>) -> Vec<Box<dyn Subcommand>> {
        vec![
            Box::new(FeedCreateCommand::new(bot.clone())),
            Box::new(FeedDeleteCommand::new(bot.clone())),
            Box::new(FeedDeleteAllCommand::new(bot.clone())),
            Box::new(FeedEditCommand::new(bot.clone())),
            Box::new(FeedResendCommand::new(bot.clone())),
            Box::new(FeedListCommand::new(bot)),
        ]
    }

    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommand,
    ) -> &'a mut CreateApplicationCommand {
        command
            .name(NAME)
            .description("Create/delete/edit status feeds in your server for automatic updates")
            .dm_permission(false)
            .default_member_permissions(Permissions::MANAGE_CHANNELS);

        for subcommand in self.subcommands.values() {
            command.create_option(|option| subcommand.register(option));
        }

        command
    }

    async fn run<'a>(
        &self,
        ctx: &Context,
        interaction: &'a ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        let subcommand_data = *options.values().next().unwrap();
        let subcommand = self
            .subcommands
            .get(&subcommand_data.name.as_ref())
            .expect("invalid subcommand");

        subcommand
            .run(
                ctx,
                interaction,
                create_command_options(&subcommand_data.options),
            )
            .await
    }

    async fn autocomplete<'a>(
        &self,
        ctx: &Context,
        interaction: &'a AutocompleteInteraction,
        options: CommandOptions<'a>,
    ) -> Option<AutocompleteResponse> {
        let subcommand_data = *options.values().next().unwrap();
        let subcommand = self.subcommands.get(&subcommand_data.name.as_ref())?;

        subcommand
            .autocomplete(
                ctx,
                interaction,
                create_command_options(&subcommand_data.options),
            )
            .await
    }
}

/// Asynchronously start the feed service for a guild if it's not already running
pub fn ensure_guild_feed_service(bot: Arc<Bot>, http: Arc<Http>, guild_id: i64) -> JoinHandle<()> {
    tokio::spawn(async move {
        Guild::create_if_missing(&bot.db_pool, guild_id)
            .await
            .unwrap();
        let services = bot.services.read().await;
        let mut channel_feed_service = services.status_feed.write().await;
        channel_feed_service
            .spawn_guild_worker(http, guild_id)
            .await;
    })
}
