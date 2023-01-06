use async_trait::async_trait;
use craftserver::{CommandOptions, Named, INVALID_REQUEST};
use serenity::{
    builder::CreateApplicationCommand,
    model::prelude::{
        command::CommandOptionType,
        interaction::application_command::ApplicationCommandInteraction, ChannelType,
    },
    prelude::Context,
};
use sqlx::{query, PgPool};

use crate::commands::view::parse_address;

use super::{CommandInfo, CommandResponse};

const NAME: &str = "create-feed";

pub struct CreateFeedCommand {
    pub db_pool: PgPool,
}

impl Named for CreateFeedCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl CommandInfo for CreateFeedCommand {
    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommand,
    ) -> &'a mut CreateApplicationCommand {
        command
            .name(NAME)
            .description("Create a status feed in a channel to monitor a server")
            .create_option(|option| {
                option
                    .name("address")
                    .description("The IP address of the server")
                    .kind(CommandOptionType::String)
                    .required(true)
            })
            .create_option(|option| {
                option
                    .name("channel")
                    .description("The channel to post status updates in")
                    .kind(CommandOptionType::Channel)
                    .channel_types(&[ChannelType::Text])
                    .required(true)
            })
            .dm_permission(false)
    }

    async fn run<'a>(
        &self,
        _ctx: &Context,
        interaction: &ApplicationCommandInteraction,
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
            "insert into update_feeds (ip, port, channel_id, guild_id) values ($1, $2, $3, $4);",
            address,
            port,
            channel_id,
            server_id
        )
        .execute(&self.db_pool)
        .await;

        if let Err(err) = query_result {
            eprintln!("Failed to save channel feed: {err}");
            return CommandResponse::Message(Box::new(move |message| {
                message.content(
                    "Your feed couldn't be saved. Contact doinkythederp if this continues."
                        .to_string(),
                )
            }));
        }

        println!("New status feed for {address_string}");

        CommandResponse::Message(Box::new(move |message| {
            message.content(format!(
                ":white_check_mark: Created a status feed for `{}` in <#{}>",
                &address_string, channel_id
            ))
        }))
    }
}
