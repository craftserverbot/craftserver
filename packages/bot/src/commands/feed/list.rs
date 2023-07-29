use std::{fmt::Display, sync::Arc};

use async_trait::async_trait;
use craftserver::{utils::string::Utf8Truncate, CommandOptions, Named};
use craftserver_utils::AsI64;
use serenity::{
    builder::CreateApplicationCommandOption,
    model::prelude::{
        command::CommandOptionType, interaction::application_command::ApplicationCommandInteraction,
    },
    prelude::Context,
};
use sqlx::{query, PgPool};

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

enum PartialFeedLocator {
    Channel {
        channel_id: i64,
        deleted: bool,
    },
    Message {
        guild_id: i64,
        channel_id: i64,
        message_id: i64,
    },
}

struct PartialFeed {
    pub ip: String,
    pub port: i32,
    pub locator: PartialFeedLocator,
}

impl Display for PartialFeed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let locator = match &self.locator {
            PartialFeedLocator::Channel {
                channel_id,
                deleted,
            } => {
                format!(
                    " in <#{}>{}",
                    channel_id,
                    if *deleted { " (message missing)" } else { "" }
                )
            }
            PartialFeedLocator::Message {
                guild_id,
                channel_id,
                message_id,
            } => format!(
                " at https://discord.com/channels/{}/{}/{}",
                guild_id, channel_id, message_id
            ),
        };

        let remaining_chars = 150 - locator.len();
        let mut name_fragment = format!("{}:{}", self.ip, self.port);
        name_fragment.utf8_truncate(remaining_chars);

        write!(f, "`{name_fragment}`{locator}")
    }
}

struct FeedsInfo {
    pub standard: Vec<PartialFeed>,
    pub edit: Vec<PartialFeed>,
    pub sidebar: Vec<PartialFeed>,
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
            .to_i64();

        let feeds = get_feeds(&self.bot.db_pool, server_id).await.unwrap();

        let feed_count = feeds.standard.len() + feeds.edit.len() + feeds.sidebar.len();

        Some(CommandResponse::Message(Box::new(move |message| {
            message
                .content(format!(
                    ":scroll: This server has {feed_count} status feed(s)."
                ))
                .embed(|embed| {
                    embed
                        .field(
                            "Standard Feeds",
                            display_feed_list("standard", feeds.standard),
                            false,
                        )
                        .field("Edit Feeds", display_feed_list("edit", feeds.edit), false)
                        .field(
                            "Sidebar Feeds",
                            display_feed_list("sidebar", feeds.sidebar),
                            false,
                        )
                })
        })))
    }
}

async fn get_feeds(db_pool: &PgPool, server_id: i64) -> sqlx::Result<FeedsInfo> {
    Ok(FeedsInfo {
        standard: {
            let records = query!(
                "select ip, port, channel_id from standard_feeds where guild_id = $1;",
                server_id
            )
            .fetch_all(db_pool)
            .await?;

            records
                .into_iter()
                .map(|record| PartialFeed {
                    ip: record.ip,
                    port: record.port,
                    locator: PartialFeedLocator::Channel {
                        channel_id: record.channel_id,
                        deleted: false,
                    },
                })
                .collect()
        },
        edit: {
            let records = query!(
                "select ip, port, channel_id, guild_id, message_id from edit_feeds where guild_id = $1;",
                server_id
            )
            .fetch_all(db_pool)
            .await?;

            records
                .into_iter()
                .map(|record| PartialFeed {
                    ip: record.ip,
                    port: record.port,
                    locator: record
                        .message_id
                        .map(|message_id| PartialFeedLocator::Message {
                            guild_id: record.guild_id,
                            channel_id: record.channel_id,
                            message_id,
                        })
                        .unwrap_or(PartialFeedLocator::Channel {
                            channel_id: record.channel_id,
                            deleted: true,
                        }),
                })
                .collect()
        },
        sidebar: {
            let records = query!(
                "select ip, port, channel_id, guild_id from sidebar_feeds where guild_id = $1;",
                server_id
            )
            .fetch_all(db_pool)
            .await?;

            records
                .into_iter()
                .map(|record| PartialFeed {
                    ip: record.ip,
                    port: record.port,
                    locator: PartialFeedLocator::Channel {
                        channel_id: record.channel_id,
                        deleted: false,
                    },
                })
                .collect()
        },
    })
}

fn display_feed_list(style: &'static str, feeds: Vec<PartialFeed>) -> String {
    if feeds.is_empty() {
        format!("*This server does not have any {style} feeds.*")
    } else {
        feeds
            .iter()
            .map(|feed| format!("- {feed}"))
            .collect::<Vec<String>>()
            .join("\n")
    }
}
