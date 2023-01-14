use std::{any::Any, sync::Arc};

use async_trait::async_trait;
use craftserver::{CommandOptions, Named, INVALID_REQUEST};
use serenity::{
    builder::{CreateApplicationCommand, CreateApplicationCommandOption},
    model::prelude::{
        command::CommandOptionType,
        interaction::application_command::ApplicationCommandInteraction, ChannelType,
    },
    prelude::Context,
};
use sqlx::{query, PgPool};

use crate::{
    commands::{view::parse_address, Subcommand},
    services::channel_feed::{self, ChannelFeedService},
    Bot,
};

use super::{CommandInfo, CommandResponse};

const NAME: &str = "standard-feed";

pub struct FeedDeleteStandardFeedCommand {
    pub bot: Arc<Bot>,
}

impl Named for FeedDeleteStandardFeedCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl Subcommand for FeedDeleteStandardFeedCommand {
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
            .description("Delete a standard-style status feed in a channel")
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
                    .description("The channel that this feed is posting to")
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
    ) -> CommandResponse<'a> {
        let Some(address_string) = options.get("address").and_then(|opt| opt.value.as_ref().and_then(|value| value.as_str()).map(|value| value.to_string())) else {
            return CommandResponse::Message(Box::new(|message| {
                    message.content(INVALID_REQUEST.to_string())
                }))
        };

        let Some(channel_id) = options.get("channel").and_then(|opt| opt.value.as_ref().and_then(|value| value.as_str()).map(|value| value.to_string()).and_then(|value| value.parse::<u64>().ok())) else {
            return CommandResponse::Message(Box::new(|message| {
                    message.content(INVALID_REQUEST.to_string())
                }))
        };

        let server_id: i64 = interaction
            .guild_id
            .expect("must be run in a server")
            .0
            .try_into()
            .expect("id too big to store");

        let channel_id: i64 = channel_id.try_into().expect("id too big to store");

        let (address, port) = parse_address(&address_string);

        let port: i32 = port.into();

        let query_result = query!(
            "delete from update_feeds where ip = $1 and port = $2 and channel_id = $3 and guild_id = $4;",
            address,
            port,
            channel_id,
            server_id
        )
        .execute(&self.bot.db_pool)
        .await;

        match query_result {
            Err(err) => {
                eprintln!("Failed to delete channel feed: {err}");
                CommandResponse::Message(Box::new(move |message| {
                    message.content(
                        "Your feed couldn't be deleted. Contact doinkythederp if this continues."
                            .to_string(),
                    )
                }))
            }
            Ok(query_result) => {
                println!("Deleted status feed for {address_string}");

                CommandResponse::Message(Box::new(move |message| {
                    message.content(if query_result.rows_affected() == 0 {
                        format!(
                        ":x: Couldn't find any standard-style feed for `{}` in <#{}>. Use `/feed list` to view available feeds.",
                        &address_string, channel_id
                    )
                    } else {format!(
                        ":wastebasket: Deleted a standard-style feed for `{}` in <#{}>",
                        &address_string, channel_id
                    ) })
                }))
            }
        }
    }
}
