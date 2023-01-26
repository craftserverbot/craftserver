use std::sync::Arc;

use async_trait::async_trait;
use craftserver::{
    feed_utils::{deserialize_bincode, search_feeds, FeedIdentity, SpecificFeedIdentity},
    AsI64, AsU64, CommandOptions, Named,
};
use elytra_ping::ping_or_timeout;
use serenity::{
    builder::CreateApplicationCommandOption,
    http::Http,
    model::prelude::{
        command::CommandOptionType,
        interaction::{
            application_command::ApplicationCommandInteraction,
            autocomplete::AutocompleteInteraction,
        },
        ChannelId,
    },
    prelude::Context,
};
use sqlx::{query, query_as};

use crate::{
    commands::{view::PING_TIMEOUT, AutocompleteResponse, Subcommand},
    services::feeds::create_feed_embed,
    Bot,
};

use super::CommandResponse;

const NAME: &str = "resend";

pub struct FeedResendCommand {
    pub bot: Arc<Bot>,
}

impl Named for FeedResendCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl Subcommand for FeedResendCommand {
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
            .description("Send another message for a status feed")
            .create_sub_option(|option| {
                option
                    .name("feed")
                    .description("The status feed that you would like the bot to resend")
                    .kind(CommandOptionType::String)
                    .required(true)
                    .set_autocomplete(true)
            })
    }

    async fn run<'a>(
        &self,
        ctx: &Context,
        interaction: &'a ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        let options = options["feed"].value.as_ref().unwrap().as_str().unwrap();
        let options: SpecificFeedIdentity = deserialize_bincode(options).expect("invalid feed");

        let http = ctx.http.clone();
        let interaction = interaction.clone();
        tokio::spawn(async move {
            async fn activate(
                http: impl AsRef<Http>,
                feed: SpecificFeedIdentity,
            ) -> Result<(), &'static str> {
                let SpecificFeedIdentity {
                    address,
                    port,
                    channel_id,
                    ..
                } = feed;

                let ping = ping_or_timeout(
                    (
                        address.clone(),
                        port.try_into().map_err(|_| {
                            ":x: An internal error occured while communicating with the database"
                        })?,
                    ),
                    PING_TIMEOUT,
                )
                .await;

                let (image, embed) = create_feed_embed(ping, address, port);

                ChannelId::from(channel_id.to_u64())
                    .send_message(&http, |mut message| {
                        if let Some(image) = image {
                            message = message.add_file(image);
                        }
                        message.embed(embed)
                    })
                    .await
                    .map_err(|_| ":x: Failed to send a status feed message. Make sure that the channel still exists and that I have access to it.")?;

                Ok(())
            }

            let response = activate(&http, options)
                .await
                .err()
                .unwrap_or(":white_check_mark: Sent a new message for this status feed.");

            interaction
                .create_followup_message(&http, |message| message.content(response))
                .await
                .expect("failed to send followup message");
        });

        Some(CommandResponse::Defer)
    }

    async fn autocomplete<'a>(
        &self,
        ctx: &Context,
        interaction: &'a AutocompleteInteraction,
        options: CommandOptions<'a>,
    ) -> Option<AutocompleteResponse> {
        let feed_option = options.get("feed")?;

        if feed_option.focused {
            let search = feed_option
                .value
                .as_ref()
                .and_then(|value| value.as_str())
                .map(|value| value.to_string())?;

            let server_id: i64 = interaction
                .guild_id
                .expect("must be run in a server")
                .0
                .to_i64();

            let all_feeds: Vec<SpecificFeedIdentity> = query_as!(
                SpecificFeedIdentity,
                r#"select ip as "address!", port as "port!", channel_id as "channel_id!", webhook_id, false as "is_edit_feed!" from standard_feeds where guild_id = $1
                    union
                    select ip as "address!", port as "port!", channel_id as "channel_id!", webhook_id, true as "is_edit_feed!" from edit_feeds where guild_id = $1;"#,
                server_id
            )
            .fetch_all(&self.bot.db_pool)
            .await
            .expect("failed to fetch feeds");

            let search_results = search_feeds(search, all_feeds, ctx).await;

            return Some(Box::new(move |autocomplete| {
                for (name, id) in search_results.into_iter() {
                    println!("{}: {}", name, id);
                    autocomplete.add_string_choice(name, id);
                }
                autocomplete
            }));
        }

        None
    }
}
