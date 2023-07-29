use std::sync::Arc;

use async_trait::async_trait;
use craftserver::{
    utils::{feeds::embed::parse_address, CommandOptionsExt},
    CommandOptions, Named, INVALID_AUTOCOMPLETION,
};
use craftserver_utils::AsI64;
use serenity::{
    builder::CreateApplicationCommandOption,
    model::prelude::{
        command::CommandOptionType,
        interaction::application_command::ApplicationCommandInteraction, ChannelType,
    },
    prelude::Context,
};
use sqlx::{PgPool, QueryBuilder};
use strum::{EnumMessage, IntoEnumIterator};
use strum_macros::{EnumIter, EnumMessage, EnumString, IntoStaticStr};

use super::CommandResponse;
use crate::{commands::Subcommand, Bot};

const NAME: &str = "delete-all";

#[derive(Debug, Clone, EnumIter, EnumString, EnumMessage, PartialEq, Eq, IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
enum FeedStyle {
    #[strum(message = "Standard-style feed")]
    Standard,
    #[strum(message = "Edit-style feed")]
    Edit,
    #[strum(message = "Sidebar-style feed")]
    Sidebar,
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
            .description("Delete many status feeds, with optional filters")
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
        let address_string = options.get_string("address");

        let channel_id = options
            .get_str("channel")
            .map(|opt| opt.parse::<u64>().unwrap().to_i64());

        let Ok(style) = options.get_from_str::<FeedStyle>("style") else {
            return Some(INVALID_AUTOCOMPLETION.into());
        };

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

        if style
            .clone()
            .map(|style| style == FeedStyle::Standard)
            .unwrap_or(true)
        {
            num_affected += delete_all_feeds(
                &self.bot.db_pool,
                "standard_feeds",
                server_id,
                channel_id,
                address_info,
            )
            .await;
        }

        if style
            .clone()
            .map(|style| style == FeedStyle::Edit)
            .unwrap_or(true)
        {
            num_affected += delete_all_feeds(
                &self.bot.db_pool,
                "edit_feeds",
                server_id,
                channel_id,
                address_info,
            )
            .await;
        }

        if style
            .clone()
            .map(|style| style == FeedStyle::Sidebar)
            .unwrap_or(true)
        {
            num_affected += delete_all_feeds(
                &self.bot.db_pool,
                "sidebar_feeds",
                server_id,
                None,
                address_info,
            )
            .await;
        }

        Some(
            format!(
                "Deleted {num_affected} {}(s).",
                style
                    .and_then(|style| style.get_message())
                    .unwrap_or("status feed")
            )
            .into(),
        )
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
        query_builder.push(" and ip = ");
        query_builder.push_bind(address);
        query_builder.push(" and port = ");
        query_builder.push_bind(port);
    }

    let result = query_builder.build().execute(db_pool).await.unwrap();
    result.rows_affected()
}
