use std::sync::Arc;

use async_trait::async_trait;
use craftserver::{CommandOptions, Named};
use serenity::{
    builder::CreateApplicationCommandOption,
    model::prelude::{
        command::CommandOptionType,
        interaction::application_command::ApplicationCommandInteraction, ChannelType,
    },
    prelude::Context,
};
use sqlx::{query_as, PgPool};

use crate::{
    commands::{CommandResponse, Subcommand},
    services::Service,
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
            .create_sub_option(|option| {
                option
                    .name("channel")
                    .description("Filter by channel")
                    .kind(CommandOptionType::Channel)
                    .channel_types(&[ChannelType::Text])
            })
    }

    async fn run<'a>(
        &self,
        ctx: &Context,
        interaction: &'a ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        let channel_id = options.get("channel").and_then(|opt| {
            opt.value
                .as_ref()
                .and_then(|value| value.as_str())
                .map(|value| value.to_string())
                .and_then(|value| value.parse::<i64>().ok())
        }); // TODO: filter using this

        let server_id: i64 = interaction
            .guild_id
            .expect("must be run in a server")
            .0
            .try_into()
            .expect("id too big to store");

        let Ok(feeds) = get_feeds(&self.bot.db_pool, server_id).await else {
            return Some(CommandResponse::Message(Box::new(move |message| {
                message.content(
                    "Your feed couldn't be saved. Contact doinkythederp if this continues."
                        .to_string(),
                )
            })));
        };

        let feed_count = feeds.standard.len() + feeds.edit.len();

        Some(CommandResponse::Message(Box::new(move |message| {
            message
                .content(format!(
                    ":scroll: This server has {} status feed(s).",
                    feed_count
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
                                    .map(|feed| {
                                        format!(
                                            "- `{}:{}` in <#{}>",
                                            feed.ip, feed.port, feed.channel_id
                                        )
                                    })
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
                                    .map(|feed| {
                                        format!(
                                            "- `{}:{}` in <#{}>",
                                            feed.ip, feed.port, feed.channel_id
                                        )
                                    })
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
            "select ip, port, channel_id from update_feeds where guild_id = $1;",
            server_id
        )
        .fetch_all(db_pool)
        .await?,
        edit: query_as!(
            PartialFeed,
            "select ip, port, channel_id from message_status_feeds where guild_id = $1;",
            server_id
        )
        .fetch_all(db_pool)
        .await?,
    })
}
