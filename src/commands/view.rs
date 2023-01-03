use std::time::Duration;

use async_trait::async_trait;
use craftserver::{CommandOptions, INVALID_REQUEST};
use minecraft_slp::ping_or_timeout;
use serenity::builder::CreateApplicationCommand;
use serenity::model::prelude::command::CommandOptionType;
use serenity::model::prelude::interaction::application_command::CommandDataOption;

use super::{CommandInfo, CommandResponse};

const NAME: &str = "view";

pub struct ViewCommand;

#[async_trait]
impl CommandInfo for ViewCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }

    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommand,
    ) -> &'a mut CreateApplicationCommand {
        command
            .name(NAME)
            .description("View information about a Minecraft server")
            .create_option(|option| {
                option
                    .name("address")
                    .description("Server's IP address")
                    .kind(CommandOptionType::String)
                    .required(true)
            })
    }

    async fn run(&self, options: CommandOptions<'_>) -> CommandResponse {
        let Some(address) = options.get("address").and_then(|opt| opt.value.as_ref().and_then(|value| value.as_str())) else {
            return CommandResponse::Message(Box::new(|message| {
                    message.content(INVALID_REQUEST.to_string())
                }))
        };
        let (address, port) = split_address(address);
        let ping = ping_or_timeout((address, port), Duration::from_secs(2)).await;
        match ping {
            Ok(ping) => {
                println!("{:?} {:?}", ping.0, ping.1);
                CommandResponse::Message(Box::new(move |message| {
                    message.content(format!("{:?}", ping.1))
                }))
            }
            Err(_) => CommandResponse::Message(Box::new(|message| {
                message.content(
                    "are you sure the server is online? failed to fetch details.".to_string(),
                )
            })),
        }
    }
}

fn split_address(address: &str) -> (&str, u16) {
    match address.split_once(':') {
        Some((address, port)) => (address, port.parse().unwrap()), // FIXME
        None => (address, 25565),
    }
}
