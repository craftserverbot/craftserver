use std::sync::Arc;

use async_trait::async_trait;
use craftserver::{
    utils::{feeds::embed::parse_address, CommandOptionsExt},
    CommandOptions, Named,
};
use craftserver_models::guild::Guild;
use craftserver_utils::AsI64;
use serenity::{
    builder::CreateApplicationCommandOption,
    model::prelude::{
        command::CommandOptionType,
        interaction::application_command::ApplicationCommandInteraction, ChannelType,
    },
    prelude::Context,
};
use sqlx::query;

use super::CommandResponse;
use crate::{commands::Subcommand, Bot};

const NAME: &str = "standard-feed";

pub struct FeedCreateStandardFeedCommand {
    pub bot: Arc<Bot>,
}

impl Named for FeedCreateStandardFeedCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl Subcommand for FeedCreateStandardFeedCommand {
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
            .description("Create a standard-style status feed in a channel to monitor a server")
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
        let address_string = options.get_str("address").unwrap();
        let channel_id = options.get_snowflake_i64("channel").unwrap();

        let server_id: i64 = interaction
            .guild_id
            .expect("must be run in a server")
            .0
            .to_i64();

        let (address, port) = parse_address(address_string);

        let port: i32 = port.into();

        query!(
            "insert into standard_feeds (ip, port, channel_id, guild_id) values ($1, $2, $3, $4);",
            address,
            port,
            channel_id,
            server_id
        )
        .execute(&self.bot.db_pool)
        .await
        .unwrap();

        println!("New status feed for {address_string}");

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

        Some(format!(
            ":white_check_mark: Created a standard-style status feed for `{address_string}` in <#{channel_id}>. \
            A status update will be posted every few minutes, and you can send one immediately with `/feed resend`.",
        ).into())
    }
}
