use ansi_term::Style;
use async_trait::async_trait;
use craftserver::{
    models::feeds::{parse_address, FeedEmbed, PING_TIMEOUT},
    CommandOptions, Named, INVALID_REQUEST,
};
use elytra_ping::{
    parse::{
        fancy_string::{FancyText, FancyTextComponent},
        ServerDescription,
    },
    ping_or_timeout, PingError, ServerPingInfo,
};
use lazy_static::lazy_static;
use regex::{Captures, Regex};
use serenity::{
    builder::{CreateApplicationCommand, CreateEmbed},
    model::prelude::{
        command::CommandOptionType,
        interaction::application_command::ApplicationCommandInteraction, AttachmentType,
    },
    prelude::Context,
    utils::Color,
};
use server_mappings::get_pretty_name;
use std::borrow::Cow;
use unindent::unindent;

use std::{collections::HashMap, sync::Arc, time::Duration};

use tokio::{sync::Mutex, time::sleep};

use crate::Bot;

use super::{CommandInfo, CommandResponse};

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
    }

    async fn run<'a>(
        &self,
        ctx: &Context,
        interaction: &'a ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        let Some(address_string) = options.get("address").and_then(|opt| opt.value.as_ref().and_then(|value| value.as_str()).map(|value| value.to_string())) else {
            return Some(CommandResponse::Message(Box::new(|message| {
                    message.content(INVALID_REQUEST.to_string())
                })))
        };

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
                let server = parse_address(&address_string);
                let ping = ping_or_timeout(server.clone(), PING_TIMEOUT).await;

                let mut response_state = response_state.lock().await;
                let should_follow_up = *response_state == ResponseState::Deferred;
                *response_state = ResponseState::Responded;
                drop(response_state);

                let embed = FeedEmbed::new(server, ping);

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
