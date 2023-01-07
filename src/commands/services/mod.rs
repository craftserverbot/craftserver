use self::{start::ServicesStartCommand, stop::ServicesStopCommand};

use super::{CommandInfo, CommandResponse, CommandType, Subcommand};
use crate::Bot;
use async_trait::async_trait;
use craftserver::{create_command_options, CommandOptions, Named, DEBUG_MODE_ONLY};
use lazy_static::lazy_static;
use serenity::{
    model::prelude::{
        command::CommandOptionType, interaction::application_command::ApplicationCommandInteraction,
    },
    prelude::Context,
};
use std::{collections::HashMap, env, str::FromStr, sync::Arc};

mod start;
mod stop;

pub struct ServicesCommand {
    pub bot: Arc<Bot>,
    pub subcommands: HashMap<&'static str, Box<dyn Subcommand>>,
}

const NAME: &str = "services";

impl Named for ServicesCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl CommandInfo for ServicesCommand {
    fn new(bot: Arc<Bot>) -> Self
    where
        Self: Sized,
    {
        ServicesCommand {
            subcommands: Self::get_subcommands(bot.clone()),
            bot,
        }
    }

    fn subcommands(bot: Arc<Bot>) -> Vec<Box<dyn Subcommand>> {
        vec![
            Box::new(ServicesStopCommand::new(bot.clone())),
            Box::new(ServicesStartCommand::new(bot)),
        ]
    }

    fn command_type(&self) -> CommandType {
        CommandType::AdminOnly
    }

    fn register<'a>(
        &self,
        mut command: &'a mut serenity::builder::CreateApplicationCommand,
    ) -> &'a mut serenity::builder::CreateApplicationCommand {
        command.name(NAME).description("Manage bot services");

        for subcommand in self.subcommands.values() {
            command = command.create_option(|option| subcommand.register(option));
        }

        command
    }

    async fn run<'a>(
        &self,
        ctx: &Context,
        interaction: &'a ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> CommandResponse<'a> {
        lazy_static! {
            static ref DEBUG_USERS: Option<Vec<u64>> =
                env::var("DEBUG_USERS").ok().map(|value| value
                    .split(',')
                    .map(|id| id
                        .parse()
                        .unwrap_or_else(|_| panic!("invalid debug_user id: `{id}`")))
                    .collect());
        }

        if env::var("DEBUG").is_err()
            || !DEBUG_USERS
                .as_ref()
                .map(|users| users.contains(&interaction.user.id.0))
                .unwrap_or(true)
        {
            return CommandResponse::Message(Box::new(|message| message.content(DEBUG_MODE_ONLY)));
        }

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
