use std::sync::Arc;

use async_trait::async_trait;
use craftserver::{CommandOptions, Named};
use serenity::{
    builder::CreateApplicationCommandOption,
    model::prelude::{
        command::CommandOptionType, interaction::application_command::ApplicationCommandInteraction,
    },
    prelude::Context,
};

use crate::{
    commands::{CommandResponse, Subcommand},
    services::Service,
    Bot,
};

pub struct ServicesStopCommand {
    bot: Arc<Bot>,
}

const NAME: &str = "stop";

impl Named for ServicesStopCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl Subcommand for ServicesStopCommand {
    fn new(bot: Arc<Bot>) -> Self {
        Self { bot }
    }

    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommandOption,
    ) -> &'a mut CreateApplicationCommandOption {
        command
            .name(NAME)
            .description("Disable a feature of the bot for the whole server")
            .kind(CommandOptionType::SubCommand)
            .create_sub_option(|option| {
                option
                    .name("feature")
                    .description("The name of the feature")
                    .kind(CommandOptionType::String)
                    .required(true)
            })
    }

    async fn run<'a>(
        &self,
        ctx: &Context,
        interaction: &'a ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> CommandResponse<'a> {
        let service = options.get("feature").unwrap().value.as_ref().unwrap();
        let service_name = service.as_str().unwrap();

        let services = self.bot.services.read().await;
        let service = services.all.get(service_name);

        let response = match service {
            Some(service) => {
                let mut service = service.write().await;
                match service.stop().await {
                    Ok(_) => format!("Successfully disabled the `{service_name}` feature."),
                    Err(err) => format!("Error while stopping the `{service_name}` service: {err}"),
                }
            }
            None => format!(
                "Could not find the feature `{service_name}`. Valid features include: {}",
                services.all.keys().copied().collect::<Vec<_>>().join(", ")
            ),
        };

        CommandResponse::Message(Box::new(|message| message.content(response)))
    }
}
