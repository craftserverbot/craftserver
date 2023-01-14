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

use self::{edit_feed::FeedDeleteEditFeedCommand, standard_feed::FeedDeleteStandardFeedCommand};

use super::{CommandInfo, CommandResponse};

mod edit_feed;
mod standard_feed;

const NAME: &str = "delete";

pub struct FeedDeleteCommand {
    pub bot: Arc<Bot>,
    pub subcommands: HashMap<&'static str, Box<dyn Subcommand>>,
}

impl Named for FeedDeleteCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl Subcommand for FeedDeleteCommand {
    fn new(bot: Arc<Bot>) -> Self {
        Self {
            bot: bot.clone(),
            subcommands: Self::get_subcommands(bot),
        }
    }

    fn subcommands(bot: Arc<Bot>) -> Vec<Box<dyn Subcommand>> {
        vec![
            Box::new(FeedDeleteStandardFeedCommand::new(bot.clone())),
            Box::new(FeedDeleteEditFeedCommand::new(bot)),
        ]
    }

    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommandOption,
    ) -> &'a mut CreateApplicationCommandOption {
        command
            .name(NAME)
            .description("Delete a feed from a channel")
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
