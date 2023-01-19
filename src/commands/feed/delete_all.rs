use std::{any::Any, str::FromStr, sync::Arc};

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
use sqlx::{query, PgPool, QueryBuilder};
use strum::{EnumMessage, IntoEnumIterator};
use strum_macros::{EnumIter, EnumMessage, EnumString, IntoStaticStr};

use crate::{
    commands::{view::parse_address, Subcommand},
    Bot,
};

use super::{CommandInfo, CommandResponse};

const NAME: &str = "delete-all";

#[derive(Debug, EnumIter, EnumString, EnumMessage, PartialEq, Eq, IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
enum FeedStyle {
    #[strum(message = "Standard-style Feeds")]
    Standard,
    #[strum(message = "Edit-style Feeds")]
    Edit,
}

pub struct FeedDeleteAllCommand {
    pub bot: Arc<Bot>,
}

impl Named for FeedDeleteAllCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl Subcommand for FeedDeleteAllCommand {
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
            .description("Delete an edit-style status feed in a channel")
            .create_sub_option(|option| {
                option
                    .name("address")
                    .description("Filter by IP address")
                    .kind(CommandOptionType::String)
            })
            .create_sub_option(|option| {
                option
                    .name("channel")
                    .description("Filter by channel the feed is posting to")
                    .kind(CommandOptionType::Channel)
                    .channel_types(&[ChannelType::Text])
            })
            .create_sub_option(|option| {
                option
                    .name("style")
                    .description("Filter by the style of the feed")
                    .kind(CommandOptionType::String);

                for style in FeedStyle::iter() {
                    let serialized: &'static str = (&style).into();
                    option.add_string_choice(style.get_message().unwrap(), serialized);
                }

                option
            })
    }

    async fn run<'a>(
        &self,
        _ctx: &Context,
        interaction: &'a ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        let address_string = options.get("address").and_then(|opt| {
            opt.value
                .as_ref()
                .and_then(|value| value.as_str())
                .map(ToString::to_string)
        });

        let channel_id: Option<i64> = options.get("channel").and_then(|opt| {
            opt.value
                .as_ref()
                .and_then(|value| value.as_str())
                .map(ToString::to_string)
                .and_then(|value| value.parse::<u64>().ok())
                .map(|value| value.try_into().expect("id too big to store"))
        });

        let style = options.get("style").and_then(|opt| {
            opt.value
                .as_ref()
                .and_then(|value| value.as_str())
                .and_then(|value| FeedStyle::from_str(value).ok())
        });

        let server_id: i64 = interaction
            .guild_id
            .expect("must be run in a server")
            .0
            .try_into()
            .expect("id too big to store");

        let address_info = address_string.map(|address_string| {
            let (address, port) = parse_address(&address_string);
            let port: i32 = port.into();
            (address, port)
        });

        let address_info = address_info
            .as_ref()
            .map(|(address, port)| (address.as_str(), *port));

        let mut num_affected = 0;

        if style != Some(FeedStyle::Standard) {
            num_affected += delete_all_feeds(
                &self.bot.db_pool,
                "update_feeds",
                server_id,
                channel_id,
                address_info,
            )
            .await;
        }

        if style != Some(FeedStyle::Edit) {
            num_affected += delete_all_feeds(
                &self.bot.db_pool,
                "message_status_feeds",
                server_id,
                channel_id,
                address_info,
            )
            .await;
        }

        Some(CommandResponse::Message(Box::new(move |message| {
            message.content(format!("Deleted {} status feed(s).", num_affected))
        })))
    }
}

/// note: `escaped_db_name` shall not be taken directly from user input
async fn delete_all_feeds(
    db_pool: &PgPool,
    escaped_table_name: &str,
    server_id: i64,
    channel_id: Option<i64>,
    address: Option<(&str, i32)>,
) -> u64 {
    let mut query_builder = QueryBuilder::new("delete from ");
    query_builder.push(escaped_table_name);
    query_builder.push(" where guild_id = ");
    query_builder.push_bind(server_id);

    if let Some(channel_id) = channel_id {
        query_builder.push(" and channel_id = ");
        query_builder.push_bind(channel_id);
    }

    if let Some((address, port)) = address {
        query_builder.push(" and address = ");
        query_builder.push_bind(address);
        query_builder.push(" and port = ");
        query_builder.push_bind(port);
    }

    let result = query_builder.build().execute(db_pool).await.unwrap();
    result.rows_affected()
}
