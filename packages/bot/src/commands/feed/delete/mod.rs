use std::{collections::HashMap, sync::Arc};

use crate::utils::{create_command_options, CommandOptions, Named};
use async_trait::async_trait;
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

use self::{edit_feed::FeedDeleteEditFeedCommand, standard_feed::FeedDeleteStandardFeedCommand};
use super::CommandResponse;
use crate::{
    commands::{
        feed::delete::sidebar_feed::FeedDeleteSidebarFeedCommand, AutocompleteResponse, Subcommand,
    },
    Bot,
};

mod edit_feed;
mod sidebar_feed;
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
            Box::new(FeedDeleteEditFeedCommand::new(bot.clone())),
            Box::new(FeedDeleteSidebarFeedCommand::new(bot)),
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
