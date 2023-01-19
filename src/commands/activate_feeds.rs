use std::sync::Arc;

use async_trait::async_trait;
use craftserver::{models::UpdateFeed, CommandOptions, Named, INVALID_REQUEST};
use elytra_ping::ping_or_timeout;
use serenity::{
    builder::CreateApplicationCommand,
    model::prelude::{
        command::CommandOptionType,
        interaction::application_command::ApplicationCommandInteraction, ChannelId, ChannelType,
    },
    prelude::Context,
};
use sqlx::{query, query_as, PgPool};

use crate::{commands::view::parse_address, Bot};

use super::{
    view::{create_server_info_builder, PING_TIMEOUT},
    CommandInfo, CommandResponse,
};

const NAME: &str = "activate-feeds";

pub struct ActivateFeedsCommand {
    pub bot: Arc<Bot>,
}

impl Named for ActivateFeedsCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl CommandInfo for ActivateFeedsCommand {
    fn new(bot: Arc<Bot>) -> Self {
        Self { bot }
    }

    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommand,
    ) -> &'a mut CreateApplicationCommand {
        command
            .name(NAME)
            .description("DEBUG: Activates all channel status feeds in this server")
            .dm_permission(false)
    }

    async fn run<'a>(
        &self,
        ctx: &Context,
        interaction: &'a ApplicationCommandInteraction,
        _options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        let guild_id: i64 = interaction
            .guild_id
            .expect("must be run in a server")
            .0
            .try_into()
            .expect("id too big to store");

        let db_pool = self.bot.db_pool.clone();
        let http = ctx.http.clone();
        let interaction = interaction.clone();

        tokio::spawn(async move {
            let feeds = UpdateFeed::all_from_guild(&db_pool, guild_id).await;

            match feeds {
                Ok(feeds) => {
                    for feed in feeds {
                        let channel_id: u64 = feed
                            .channel_id
                            .try_into()
                            .expect("invalid db data, negative channel id");
                        let channel_id: ChannelId = channel_id.into();

                        let ping = ping_or_timeout(
                            (
                                feed.ip.clone(),
                                feed.port
                                    .try_into()
                                    .expect("invalid db data, port value too big"),
                            ),
                            PING_TIMEOUT,
                        )
                        .await;

                        if let Err(err) = channel_id
                            .send_message(&http, |mut message| {
                                let (image, embed) = create_server_info_builder(
                                    ping,
                                    match feed.port {
                                        25565 => feed.ip,
                                        _ => format!("{}:{}", feed.ip, feed.port),
                                    },
                                );

                                if let Some(image) = image {
                                    message = message.add_file(image);
                                }

                                message.embed(embed)
                            })
                            .await
                        {
                            eprintln!("failed to send status feed message: {err}");
                        }
                    }

                    if let Err(err) = interaction
                        .create_followup_message(&http, |message| {
                            message.content(
                                ":white_check_mark: Activated all feeds in this server."
                                    .to_string(),
                            )
                        })
                        .await
                    {
                        eprintln!("failed to send followup message: {err}");
                    }
                }
                Err(err) => {
                    eprintln!("Failed to load channel feeds for server {guild_id}: {err}");

                    if let Err(err) = interaction
                        .create_followup_message(&http, |message| {
                            message.content(
                            "Feeds could not be loaded. Contact doinkythederp if this continues."
                                .to_string(),
                        )
                        })
                        .await
                    {
                        eprintln!("failed to send followup message: {err}");
                    }
                }
            };
        });

        Some(CommandResponse::Defer)
    }
}
