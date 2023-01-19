use self::{
    disable::FeatureDisableCommand, enable::FeatureEnableCommand, list::FeatureListCommand,
};

use super::{CommandInfo, CommandResponse, CommandType, Subcommand};
use crate::Bot;
use async_trait::async_trait;
use craftserver::{create_command_options, CommandOptions, Named, DEBUG_MODE_ONLY};
use lazy_static::lazy_static;
use serenity::{
    model::{
        prelude::{
            command::CommandOptionType,
            interaction::application_command::ApplicationCommandInteraction,
        },
        Permissions,
    },
    prelude::Context,
};
use std::{collections::HashMap, env, str::FromStr, sync::Arc};

mod disable;
mod enable;
mod list;

pub struct FeatureCommand {
    pub bot: Arc<Bot>,
    pub subcommands: HashMap<&'static str, Box<dyn Subcommand>>,
}

const NAME: &str = "feature";

impl Named for FeatureCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl CommandInfo for FeatureCommand {
    fn new(bot: Arc<Bot>) -> Self
    where
        Self: Sized,
    {
        FeatureCommand {
            subcommands: Self::get_subcommands(bot.clone()),
            bot,
        }
    }

    fn subcommands(bot: Arc<Bot>) -> Vec<Box<dyn Subcommand>> {
        vec![
            Box::new(FeatureDisableCommand::new(bot.clone())),
            Box::new(FeatureListCommand::new(bot.clone())),
            Box::new(FeatureEnableCommand::new(bot)),
        ]
    }

    fn register<'a>(
        &self,
        mut command: &'a mut serenity::builder::CreateApplicationCommand,
    ) -> &'a mut serenity::builder::CreateApplicationCommand {
        command
            .name(NAME)
            .description("Advanced: Manage different features of the bot for the whole server")
            .default_member_permissions(Permissions::MANAGE_CHANNELS);

        for subcommand in self.subcommands.values() {
            command = command.create_option(|option| subcommand.register(option));
        }

        command
    }

    async fn run<'a>(
        &self,
        ctx: &Context,
        interaction: &'a ApplicationCommandInteraction,
        _options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        let subcommand_data = &interaction.data.options[0];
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
