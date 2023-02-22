use std::{hash::Hash, sync::Arc};

use async_trait::async_trait;
use craftserver::{
    feed_utils::{deserialize_bincode, search_feeds, FeedIdentity, FeedInfo, SpecificFeedIdentity},
    models::feeds::{FeedEmbed, StandardFeed, WEBHOOK_TOKEN_CACHE},
    AsI64, AsU16, AsU64, CommandOptions, Named,
};

use dashmap::DashMap;
use elytra_ping::ping_or_timeout;
use futures::join;
use hashers::fx_hash::FxHasher64;
use serde::{Deserialize, Serialize};
use serde_json::json;
use serenity::{
    builder::{CreateApplicationCommandOption, CreateMessage},
    model::{
        prelude::{
            command::CommandOptionType,
            interaction::{
                application_command::ApplicationCommandInteraction,
                autocomplete::AutocompleteInteraction,
            },
            Channel, ChannelId, GuildChannel,
        },
        webhook,
    },
    prelude::Context,
};
use sqlx::{query, query_as, QueryBuilder};

use crate::{
    commands::{AutocompleteResponse, Subcommand},
    Bot,
};

use super::CommandResponse;

const NAME: &str = "webhook";

pub struct FeedEditWebhookCommand {
    pub bot: Arc<Bot>,
}

impl Named for FeedEditWebhookCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl Subcommand for FeedEditWebhookCommand {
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
            .description("Enable or disable webhook mode")
            .create_sub_option(|option| {
                option
                    .name("feed")
                    .description("The feed that will be edited")
                    .kind(CommandOptionType::String)
                    .required(true)
                    .set_autocomplete(true)
            })
            .create_sub_option(|option| {
                option
                    .name("use-webhooks")
                    .description("Use webhooks when sending messages to this feed")
                    .kind(CommandOptionType::Boolean)
                    .required(true)
            })
    }

    async fn run<'a>(
        &self,
        ctx: &Context,
        interaction: &'a ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        let feed: SpecificFeedIdentity =
            deserialize_bincode(options["feed"].value.as_ref().unwrap().as_str().unwrap())
                .expect("invalid feed");
        let use_webhooks = options["use-webhooks"]
            .value
            .as_ref()
            .unwrap()
            .as_bool()
            .unwrap();

        // first we make sure we have perms to create webhooks
        // and that the channel exists

        let channel_id = feed.channel_id.to_u64();
        let feed_channel = match ctx.cache.guild_channel(channel_id) {
            Some(channel) => Ok(channel),
            None => ctx
                .http
                .get_channel(channel_id)
                .await
                .ok()
                .ok_or(":x: This feed's channel has been deleted.")
                .map(|channel| channel.guild().unwrap()),
        };

        let can_create_webhooks = {
            feed_channel.as_ref().and_then(|channel| {
                let perms = channel
                    .permissions_for_user(&ctx.cache, ctx.cache.current_user_id())
                    .unwrap();
                if perms.manage_webhooks() || perms.administrator() {
                    Ok(())
                } else {
                    Err(&":x: I don't have permission to manage webhooks in the status feed's channel.")
                }
            })
        };

        let mut err_msg = feed_channel.as_ref().err().copied();
        if use_webhooks {
            err_msg = err_msg.or(can_create_webhooks.err().copied());
        }

        if let Some(msg) = err_msg {
            let msg = msg.to_owned();
            return Some(CommandResponse::Message(Box::new(|message| {
                message.content(msg)
            })));
        }

        // now we defer the command and move into another task

        let http = ctx.http.clone();
        let db_pool = self.bot.db_pool.clone();
        let interaction = interaction.clone();
        tokio::spawn(async move {
            let webhook = {
                if use_webhooks {
                    let mut address_string = feed.address.clone();

                    // truncate in case someone's huge address is too long for the webhook name
                    utf8_truncate(&mut address_string, 50);
                    let webhook_data = json!({ "name": format!("{} Status Feed", address_string) });
                    let webhook = http
                        .create_webhook(
                            feed.channel_id.to_u64(),
                            &webhook_data,
                            Some(&format!(
                                "{} enabled webhook mode for a status feed",
                                interaction.user.tag()
                            )),
                        )
                        .await;
                    match webhook {
                        Ok(webhook) => Some(webhook),
                        Err(err) => {
                            interaction
                                .create_followup_message(&http, |message| {
                                    message.content(format!(":x: {err}"))
                                })
                                .await
                                .unwrap();
                            return;
                        }
                    }
                } else {
                    None
                }
            };

            // we'll try to delete the webhook, but if it fails, we'll just tell the user to do it themself
            let mut webhook_delete_failed = false;

            let message_id = if feed.is_edit_feed {
                let embed = FeedEmbed::via_ping((feed.address.clone(), feed.port.to_u16())).await;
                if let Some(ref webhook) = webhook {
                    let message = embed
                        .webhook(&http, webhook.id.0, webhook.token.clone())
                        .await
                        .unwrap();
                    Some(message.id)
                } else {
                    if let Some(webhook_id) = feed.webhook_id {
                        let result = if let Some(token) = WEBHOOK_TOKEN_CACHE
                            .get_or_init(DashMap::new)
                            .get(&webhook_id)
                        {
                            http.delete_webhook_with_token(webhook_id.to_u64(), &token)
                                .await
                        } else {
                            http.delete_webhook(webhook_id.to_u64()).await
                        };
                        webhook_delete_failed = result.is_err();
                    }

                    match embed.message(&http, ChannelId(channel_id)).await {
                        Ok(message) => Some(message.id),
                        Err(_) => {
                            interaction
                            .create_followup_message(&http, |message| {
                                message.content(
                                    ":x: I don't have permission to send a new message in the status feed's channel."
                                )
                            })
                            .await
                            .unwrap();
                            return;
                        }
                    }
                }
            } else {
                None
            };

            let mut query = QueryBuilder::new("update ");
            query.push(if feed.is_edit_feed {
                "edit_feeds"
            } else {
                "standard_feeds"
            });
            query.push(" set webhook_id = ");
            query.push_bind(webhook.map(|webhook| webhook.id.0.to_i64()));
            if let Some(message_id) = message_id {
                query.push(", message_id = ");
                query.push_bind(message_id.0.to_i64());
            }
            query.push(" where ip = ");
            query.push_bind(feed.address);
            query.push(" and port = ");
            query.push_bind(feed.port);
            query.push(" and channel_id = ");
            query.push_bind(feed.channel_id);
            query
                .build()
                .execute(&db_pool)
                .await
                .expect("failed to update feed webhook id");

            let mut response = format!(
                "{} - Webhook mode is now {}",
                if use_webhooks {
                    ":green_square:"
                } else {
                    ":yellow_square:"
                },
                if use_webhooks {
                    "enabled. You can edit the name and avatar in Discord's Channel Settings > Integrations > Webhooks."
                } else {
                    "disabled."
                }
            );

            if webhook_delete_failed {
                response += " The webhook can be deleted in Discord's Channel Settings > Integrations > Webhooks."
            }

            interaction
                .create_followup_message(&http, |message| message.content(response))
                .await
                .unwrap();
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
                .try_into()
                .expect("id too big to store");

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
                    autocomplete.add_string_choice(name, id);
                }
                autocomplete
            }));
        }

        None
    }
}

// adapted from https://gist.github.com/dginev/f6da5e94335d545e0a7b
fn utf8_truncate(input: &mut String, maxsize: usize) {
    let mut utf8_maxsize = input.len();
    if utf8_maxsize >= maxsize {
        // add space for the elipsis
        utf8_maxsize -= 1;
        {
            let mut char_iter = input.char_indices();
            while utf8_maxsize >= maxsize {
                utf8_maxsize = match char_iter.next_back() {
                    Some((index, _)) => index,
                    _ => 0,
                };
            }
        } // Extra {} wrap to limit the immutable borrow of char_indices()
        input.truncate(utf8_maxsize);
        *input += "\u{2026}"; // ... character
    }
}
