use std::sync::Arc;

use crate::utils::{
    feeds::{
        embed::{parse_address, FeedEmbed},
        RunnableFeed,
    },
    CommandOptions, CommandOptionsExt, Named,
};
use async_trait::async_trait;
use craftserver_models::feeds::standard::StandardFeed;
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
            .create_sub_option(|option| {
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
        let address_string = options.get_str("address").unwrap();
        let channel_id = options.get_snowflake_i64("channel").unwrap();
        let bedrock = options.get_bool("bedrock").unwrap_or(false);

        let server_id: i64 = interaction
            .guild_id
            .expect("must be run in a server")
            .0
            .to_i64();

        let (address, port) = parse_address(address_string, bedrock);

        let port: i32 = port.into();

        query!(
            "insert into standard_feeds (ip, port, channel_id, guild_id, is_bedrock) values ($1, $2, $3, $4, $5);",
            address,
            port,
            channel_id,
            server_id,
            bedrock,
        )
        .execute(&self.bot.db_pool)
        .await
        .unwrap();

        println!("New status feed for {address_string}");

        let db_pool = self.bot.db_pool.clone();
        let http = ctx.http.clone();
        tokio::spawn(async move {
            let temp_feed = StandardFeed {
                channel_id,
                guild_id: server_id,
                ip: address,
                port,
                is_bedrock: bedrock,
                id: 0,
                last_data_hash: None,
                webhook_id: None,
            };
            let embed = FeedEmbed::new_from_feed(&temp_feed, &db_pool).await;
            _ = temp_feed.update(&embed, &http, &db_pool, true).await;
        });

        Some(format!(
            ":white_check_mark: Created a standard-style status feed for `{address_string}` in <#{channel_id}>.",
        ).into())
    }
}
