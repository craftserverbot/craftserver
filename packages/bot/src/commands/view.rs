use std::{sync::Arc, time::Duration};

use crate::utils::{
    CommandOptions, Named,
    {feeds::embed::FeedEmbed, CommandOptionsExt},
};
use async_trait::async_trait;
use dashmap::DashMap;
use lazy_static::lazy_static;
use serenity::{
    builder::{CreateApplicationCommand, CreateComponents},
    model::prelude::{
        command::CommandOptionType, component::ButtonStyle,
        interaction::application_command::ApplicationCommandInteraction,
    },
    prelude::Context,
};
use tokio::{sync::Mutex, time::sleep};

use super::{CommandInfo, CommandResponse};
use crate::Bot;

const NAME: &str = "view";

pub struct ViewCommand {
    bot: Arc<Bot>,
}

impl Named for ViewCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl CommandInfo for ViewCommand {
    fn new(bot: Arc<Bot>) -> Self {
        Self { bot }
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
        let bedrock = options.get_bool("bedrock");

        VIEW_COMMAND_CACHE.insert(interaction.id.0, address.clone());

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
            let db_pool = self.bot.db_pool.clone();
            tokio::spawn(async move {
                let embed = FeedEmbed::new_from_address_str(&address, bedrock, &db_pool).await;

                let mut response_state = response_state.lock().await;
                let should_follow_up = *response_state == ResponseState::Deferred;
                *response_state = ResponseState::Responded;
                drop(response_state);

                if should_follow_up {
                    embed
                        .followup_interaction(&http, &interaction, |msg| {
                            msg.set_components(create_components(embed.is_bedrock()));
                        })
                        .await
                        .expect("failed to follow up view command");
                } else {
                    embed
                        .interaction(&http, &interaction, |msg| {
                            msg.set_components(create_components(embed.is_bedrock()));
                        })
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

pub fn create_components(bedrock: bool) -> CreateComponents {
    let mut components = CreateComponents::default();
    let new_state = if bedrock { "Java" } else { "Bedrock" };
    components.create_action_row(|row| {
        row.create_button(|btn| {
            btn.label(format!("Switch to {new_state}"))
                .style(ButtonStyle::Secondary)
                .custom_id(new_state)
                .emoji('↔')
        })
    });
    components
}

lazy_static! {
    pub static ref VIEW_COMMAND_CACHE: DashMap<u64, String> = DashMap::new();
}
