use std::sync::Arc;

use crate::utils::{
    feeds::embed::{parse_address, FeedEmbed},
    CommandOptions, CommandOptionsExt, Named,
};
use async_trait::async_trait;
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
        let channel_id = options.get_snowflake("channel").unwrap();
        let bedrock = options.get_bool("bedrock").unwrap_or(false);

        let server_id: i64 = interaction
            .guild_id
            .expect("must be run in a server")
            .0
            .to_i64();

        let channel_id_number = channel_id.to_i64();
        let channel_id = ChannelId::from(channel_id);

        let address = parse_address(address_string, bedrock);
        let embed = FeedEmbed::new_from_address(address.clone(), bedrock).await;
        let Ok(message) = embed.message(&ctx.http, channel_id).await else {
            return Some(format!("Couldn't send a message in <#{channel_id_number}>. Check my permissions and try again.").into());
        };

        let port: i32 = address.1.into();
        let message_id: i64 = message.id.0.to_i64();

        query!(
            "insert into edit_feeds (ip, port, channel_id, message_id, guild_id, is_bedrock) \
            values ($1, $2, $3, $4, $5, $6);",
            address.0,
            port,
            channel_id_number,
            message_id,
            server_id,
            bedrock,
        )
        .execute(&self.bot.db_pool)
        .await
        .unwrap();

        println!("New edit feed for {address_string}");

        Some(
            format!(
                ":white_check_mark: Created an edit-style status \
                feed for `{address_string}` in <#{channel_id}>"
            )
            .into(),
        )
    }
}
