use std::{sync::Arc, time::Duration};

use crate::utils::{
    CommandOptions, Named,
    {
        feeds::{
            embed::{parse_address, FeedEmbed},
            PING_TIMEOUT,
        },
        CommandOptionsExt,
    },
};
use async_trait::async_trait;
use elytra_ping::ping_or_timeout;
use serenity::{
    builder::CreateApplicationCommand,
    model::prelude::{
        command::CommandOptionType, interaction::application_command::ApplicationCommandInteraction,
    },
    prelude::Context,
};
use tokio::{sync::Mutex, time::sleep};

use super::{CommandInfo, CommandResponse};
use crate::Bot;

const NAME: &str = "view";

pub struct ViewCommand;

impl Named for ViewCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl CommandInfo for ViewCommand {
    fn new(_bot: Arc<Bot>) -> Self {
        Self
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
            .create_option(|option| {
                option
                    .name("bedrock")
                    .description("Is this a Bedrock Edition server?")
                    .kind(CommandOptionType::Boolean)
            })
    }

    async fn run<'a>(
        &self,
        ctx: &Context,
        interaction: &'a ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        let address = options.get_string("address").unwrap();
        let bedrock = options.get_bool("bedrock").unwrap_or(false);

        #[derive(PartialEq, Eq)]
        enum ResponseState {
            None,
            Deferred,
            Responded,
        }

        let response_state = Arc::new(Mutex::new(ResponseState::None));

        {
            let http = ctx.http.clone();
            let interaction = interaction.clone();
            let response_state = response_state.clone();
            tokio::spawn(async move {
                let embed = FeedEmbed::new_from_address_str(&address, bedrock).await;

                let mut response_state = response_state.lock().await;
                let should_follow_up = *response_state == ResponseState::Deferred;
                *response_state = ResponseState::Responded;
                drop(response_state);

                if should_follow_up {
                    embed
                        .followup_interaction(&http, &interaction)
                        .await
                        .expect("failed to follow up view command");
                } else {
                    embed
                        .interaction(&http, &interaction)
                        .await
                        .expect("failed to follow up view command");
                }
            });
        }

        sleep(Duration::from_secs(2)).await;

        {
            let mut response_state = response_state.lock().await;
            if *response_state == ResponseState::None {
                *response_state = ResponseState::Deferred;
                Some(CommandResponse::Defer)
            } else {
                None
            }
        }
    }
}
