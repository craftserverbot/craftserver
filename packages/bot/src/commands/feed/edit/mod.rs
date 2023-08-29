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

use self::webhook::FeedEditWebhookCommand;
use super::CommandResponse;
use crate::{
    commands::{AutocompleteResponse, Subcommand},
    Bot,
};

mod sidebar_feed;
mod webhook;

const NAME: &str = "edit";

pub struct FeedEditCommand {
    pub bot: Arc<Bot>,
    pub subcommands: HashMap<&'static str, Box<dyn Subcommand>>,
}

impl Named for FeedEditCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl Subcommand for FeedEditCommand {
    fn new(bot: Arc<Bot>) -> Self {
        Self {
            bot: bot.clone(),
            subcommands: Self::get_subcommands(bot),
        }
    }

    fn subcommands(bot: Arc<Bot>) -> Vec<Box<dyn Subcommand>> {
        vec![Box::new(FeedEditWebhookCommand::new(bot))]
    }

    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommandOption,
    ) -> &'a mut CreateApplicationCommandOption {
        command
            .name(NAME)
            .description("Edit a status feed")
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
