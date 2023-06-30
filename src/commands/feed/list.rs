use std::{fmt::Display, sync::Arc};

use async_trait::async_trait;
use craftserver::{utils::string::Utf8Truncate, CommandOptions, Named};
use serenity::{
    builder::CreateApplicationCommandOption,
    model::prelude::{
        command::CommandOptionType,
        interaction::application_command::ApplicationCommandInteraction, ChannelType,
    },
    prelude::Context,
};
use sqlx::{query::Query, query_as, PgPool, Postgres, QueryBuilder};

use crate::{
    commands::{CommandResponse, Subcommand},
    Bot,
};

pub struct FeedListCommand {
    bot: Arc<Bot>,
}

const NAME: &str = "list";

impl Named for FeedListCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

struct PartialFeed {
    pub ip: String,
    pub port: i32,
    pub channel_id: i64,
}

impl Display for PartialFeed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let channel_fragment = format!(" in <#{}>", self.channel_id);

        let remaining_chars = 80 - channel_fragment.len();
        let mut name_fragment = format!("{}:{}", self.ip, self.port);
        name_fragment.utf8_truncate(remaining_chars);

        write!(f, "`{name_fragment}`{channel_fragment}")
    }
}

struct FeedsInfo {
    pub standard: Vec<PartialFeed>,
    pub edit: Vec<PartialFeed>,
}

#[async_trait]
impl Subcommand for FeedListCommand {
    fn new(bot: Arc<Bot>) -> Self {
        Self { bot }
    }

    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommandOption,
    ) -> &'a mut CreateApplicationCommandOption {
        command
            .name(NAME)
            .description("List all status feeds")
            .kind(CommandOptionType::SubCommand)
    }

    async fn run<'a>(
        &self,
        _ctx: &Context,
        interaction: &'a ApplicationCommandInteraction,
        _options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        let server_id: i64 = interaction
            .guild_id
            .expect("must be run in a server")
            .0
            .try_into()
            .expect("id too big to store");

        let feeds = get_feeds(&self.bot.db_pool, server_id).await.unwrap();

        let feed_count = feeds.standard.len() + feeds.edit.len();

        Some(CommandResponse::Message(Box::new(move |message| {
            message
                .content(format!(
                    ":scroll: This server has {feed_count} status feed(s)."
                ))
                .embed(|embed| {
                    embed
                        .field(
                            "Standard Feeds",
                            if feeds.standard.is_empty() {
                                "*This server does not have any standard feeds.*".to_string()
                            } else {
                                feeds
                                    .standard
                                    .iter()
                                    .map(|feed| format!("- {feed}"))
                                    .collect::<Vec<String>>()
                                    .join("\n")
                            },
                            false,
                        )
                        .field(
                            "Edit Feeds",
                            if feeds.edit.is_empty() {
                                "*This server does not have any edit feeds.*".to_string()
                            } else {
                                feeds
                                    .edit
                                    .iter()
                                    .map(|feed| format!("- {feed}",))
                                    .collect::<Vec<String>>()
                                    .join("\n")
                            },
                            false,
                        )
                })
        })))
    }
}

async fn get_feeds(db_pool: &PgPool, server_id: i64) -> sqlx::Result<FeedsInfo> {
    Ok(FeedsInfo {
        standard: query_as!(
            PartialFeed,
            "select ip, port, channel_id from standard_feeds where guild_id = $1;",
            server_id
        )
        .fetch_all(db_pool)
        .await?,
        edit: query_as!(
            PartialFeed,
            "select ip, port, channel_id from edit_feeds where guild_id = $1;",
            server_id
        )
        .fetch_all(db_pool)
        .await?,
    })
}
