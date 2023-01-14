use std::{any::Any, collections::HashMap, sync::Arc};

use async_trait::async_trait;
use craftserver::{create_command_options, CommandOptions, Named, INVALID_REQUEST};
use serenity::{
    builder::{CreateApplicationCommand, CreateApplicationCommandOption},
    model::prelude::{
        command::CommandOptionType,
        interaction::application_command::ApplicationCommandInteraction, ChannelType,
    },
    prelude::Context,
};
use sqlx::{query, PgPool};

use crate::{
    commands::{view::parse_address, Subcommand},
    services::channel_feed::{self, ChannelFeedService},
    Bot,
};

use self::{edit_feed::FeedCreateEditFeedCommand, standard_feed::FeedCreateStandardFeedCommand};

use super::{CommandInfo, CommandResponse};

mod edit_feed;
mod standard_feed;

const NAME: &str = "create";

pub struct FeedCreateCommand {
    pub bot: Arc<Bot>,
    pub subcommands: HashMap<&'static str, Box<dyn Subcommand>>,
}

impl Named for FeedCreateCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl Subcommand for FeedCreateCommand {
    fn new(bot: Arc<Bot>) -> Self {
        Self {
            bot: bot.clone(),
            subcommands: Self::get_subcommands(bot),
        }
    }

    fn subcommands(bot: Arc<Bot>) -> Vec<Box<dyn Subcommand>> {
        vec![
            Box::new(FeedCreateStandardFeedCommand::new(bot.clone())),
            Box::new(FeedCreateEditFeedCommand::new(bot)),
        ]
    }

    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommandOption,
    ) -> &'a mut CreateApplicationCommandOption {
        command
            .name(NAME)
            .description("Create a feed in a channel to monitor a server")
            .kind(CommandOptionType::SubCommandGroup);

        for subcommand in self.subcommands.values() {
            command.create_sub_option(|option| subcommand.register(option));
        }

        command
    }

    async fn run<'a>(
        &self,
        ctx: &Context,
        interaction: &'a ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> CommandResponse<'a> {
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
}
