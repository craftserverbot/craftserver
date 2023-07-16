use std::sync::Arc;

use async_trait::async_trait;
use craftserver::{
    utils::feeds::embed::{parse_address, FeedEmbed},
    CommandOptions, Named, INVALID_REQUEST,
};
use craftserver_models::guild::Guild;
use craftserver_utils::AsI64;
use serenity::{
    builder::CreateApplicationCommandOption,
    model::prelude::{
        command::CommandOptionType,
        interaction::application_command::ApplicationCommandInteraction, ChannelId, ChannelType,
    },
    prelude::Context,
};
use sqlx::query;

use super::CommandResponse;
use crate::{commands::Subcommand, Bot};

const NAME: &str = "edit-feed";

pub struct FeedCreateEditFeedCommand {
    pub bot: Arc<Bot>,
}

impl Named for FeedCreateEditFeedCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl Subcommand for FeedCreateEditFeedCommand {
    fn new(bot: Arc<Bot>) -> Self {
        Self { bot }
    }

    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommandOption,
    ) -> &'a mut CreateApplicationCommandOption {
        command
            .name(NAME)
            .kind(CommandOptionType::SubCommand)
            .description("Create an edit-style status feed in a channel to monitor a server")
            .create_sub_option(|option| {
                option
                    .name("address")
                    .description("The IP address of the server")
                    .kind(CommandOptionType::String)
                    .required(true)
            })
            .create_sub_option(|option| {
                option
                    .name("channel")
                    .description("The channel to post status updates in")
                    .kind(CommandOptionType::Channel)
                    .channel_types(&[ChannelType::Text])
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

        let Some(channel_id) = options.get("channel").and_then(|opt| opt.value.as_ref().and_then(|value| value.as_str()).map(|value| value.to_string()).and_then(|value| value.parse::<u64>().ok())) else {
            return Some(CommandResponse::Message(Box::new(|message| {
                    message.content(INVALID_REQUEST.to_string())
                })))
        };

        let server_id: i64 = interaction
            .guild_id
            .expect("must be run in a server")
            .0
            .try_into()
            .expect("id too big to store");

        let channel_id_number: i64 = channel_id.try_into().expect("id too big to store");
        let channel_id = ChannelId::from(channel_id);

        let (address, port) = parse_address(&address_string);
        let embed = FeedEmbed::via_ping((address.clone(), port)).await;
        let Ok(message) = embed.message(&ctx.http, channel_id).await else {
                return Some(CommandResponse::Message(Box::new(move |message| {
                message.content(
                    "Couldn't send a message in <#{channel_id_number}>. Check my permissions and try again."
                        .to_string(),
                )
            })));
            };

        let port: i32 = port.into();
        let message_id: i64 = message.id.0.to_i64();

        query!(
            "insert into edit_feeds (ip, port, channel_id, message_id, guild_id) values ($1, $2, $3, $4, $5);",
            address,
            port,
            channel_id_number,
            message_id,
            server_id
        )
        .execute(&self.bot.db_pool)
        .await
        .unwrap();

        println!("New edit feed for {address_string}");

        {
            let bot = self.bot.clone();
            let http = ctx.http.clone();
            tokio::spawn(async move {
                Guild::create_if_missing(&bot.db_pool, server_id)
                    .await
                    .unwrap();
                let services = bot.services.read().await;
                let mut channel_feed_service = services.status_feed.write().await;
                channel_feed_service
                    .spawn_guild_worker(http, server_id)
                    .await;
            });
        }

        Some(CommandResponse::Message(Box::new(move |message| {
            message.content(format!(
                ":white_check_mark: Created an edit-style status feed for `{}` in <#{}>",
                &address_string, channel_id
            ))
        })))
    }
}
