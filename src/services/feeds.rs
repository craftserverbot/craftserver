use super::{Service, ShutdownSignal};
use crate::commands::view::{create_server_info_builder, PING_TIMEOUT};
use async_trait::async_trait;
use craftserver::{
    models::{EditFeed, Guild, StandardFeed, WebhookFeed},
    task_pool::{NamedTaskPool, NamedTaskPoolError},
    AsI64, AsU64, DurationExt, Named,
};
use elytra_ping::{ping_or_timeout, PingError, ServerPingInfo};
use hashers::fx_hash::FxHasher64;
use serde_json::{json, Value};
use serenity::{
    builder::{CreateEmbed, CreateMessage},
    http::Http,
    json::hashmap_to_json_map,
    model::prelude::{AttachmentType, ChannelId},
    prelude::Context,
};
use sqlx::{query, query_as, PgPool};
use std::{
    backtrace::Backtrace,
    error::Error,
    hash::{Hash, Hasher},
    sync::Arc,
    time::{Duration, Instant},
};

use tokio::{sync::mpsc::error::TryRecvError, time::sleep_until};

pub struct FeedsService {
    db_pool: PgPool,
    tasks: NamedTaskPool<i64, ShutdownSignal>,
    running: bool,
}

pub const NAME: &str = "status-feeds";

impl Named for FeedsService {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl Service for FeedsService {
    async fn start(&mut self, ctx: &Context) -> Result<(), Box<dyn Error>> {
        let guilds_with_feeds = Guild::all_ids(&self.db_pool).await?;
        let guilds: Vec<i64> = ctx
            .cache
            .guilds()
            .into_iter()
            .map(|guild| guild.0.to_i64())
            .filter(|guild| guilds_with_feeds.contains(guild))
            .collect();

        println!("info: starting feed workers for {} guilds", guilds.len());

        self.running = true;

        for guild in guilds {
            self.spawn_guild_worker(ctx.http.clone(), guild).await;
        }

        Ok(())
    }

    async fn stop(&mut self) -> Result<(), Box<dyn Error>> {
        self.running = false;
        self.tasks.broadcast(&ShutdownSignal).await;

        Ok(())
    }
}

impl FeedsService {
    pub fn new(db_pool: PgPool) -> Self {
        Self {
            db_pool,
            tasks: NamedTaskPool::new(),
            running: false,
        }
    }

    pub async fn spawn_guild_worker(&mut self, http: Arc<Http>, guild: i64) {
        if !self.running {
            return;
        }

        if self.tasks.task_handles.read().await.contains_key(&guild) {
            return;
        }

        let db_pool = self.db_pool.clone();

        self.tasks
            .spawn_as(guild, |mut rx| async move {

                let mut next_tick = Instant::now();

                loop {
                    sleep_until(next_tick.into()).await;

                    let Ok(guild_info) = query_as!(Guild, "select * from guilds where id = $1;", guild)
                        .fetch_one(&db_pool)
                        .await else {
                            eprintln!("ERROR: Attempted to start a feed worker to handle guild {guild}, but there's no info about it in the database.");
                            eprintln!("{}", Backtrace::capture());
                            return;
                        };

                    let tick_duration = Duration::from_mins(guild_info.feed_refresh_mins.try_into().expect("feed refresh time is negative"));
                    next_tick += tick_duration;


                    // shutdown if a signal has been recieved
                    match rx.try_recv() {
                        Err(TryRecvError::Empty) => {}
                        _ => break,
                    }

                    let standard_feeds = StandardFeed::all_from_guild(&db_pool, guild).await;
                    match standard_feeds {
                        Ok(feeds) => {
                            for feed in feeds {
                                let channel_id: ChannelId = feed.channel_id.to_u64().into();

                                let ping = ping_or_timeout(
                                    (
                                        feed.ip.clone(),
                                        feed.port.try_into()
                                            .expect("invalid db data, port value too big"),
                                    ),
                                    PING_TIMEOUT,
                                )
                                .await;

                                let hash = hash_ping_result(&ping);

                                if let Some(last_data_hash) = feed.last_data_hash {
                                    if hash == last_data_hash {
                                        continue;
                                    }
                                }

                                if let Err(err) = query!("update standard_feeds set last_data_hash = $1 where ip = $2 and port = $3 and channel_id = $4;", hash, feed.ip, feed.port, feed.channel_id).execute(&db_pool).await {
                                    eprint!("ERROR - failed to update the last seen data for an update feed in guild {}: {}", guild, err);
                                };

                                let (image, embed) = create_feed_embed(ping, feed.ip, feed.port);
                                if let Err(err) = channel_id
                                    .send_message(&http, |mut message| {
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
                        }
                        Err(err) => {
                            eprintln!("Failed to load standard feeds for server {guild}: {err}");
                        }
                    };


                    let edit_feeds = EditFeed::all_from_guild(&db_pool, guild).await;
                    match edit_feeds {
                        Ok(feeds) => {
                            for feed in feeds {
                                let Some(message_id) = feed.message_id else {
                                    continue;
                                };

                                let message_id = message_id.to_u64();
                                let channel_id: ChannelId = feed.channel_id.to_u64().into();

                                let ping = ping_or_timeout(
                                    (
                                        feed.ip.clone(),
                                        feed.port.try_into()
                                            .expect("invalid db data, port value too big"),
                                    ),
                                    PING_TIMEOUT,
                                )
                                .await;

                                let (image, embed) = create_feed_embed(ping, feed.ip, feed.port);
                                if let Err(err) = channel_id
                                    .edit_message(&http, message_id, |mut message| {
                                        if let Some(image) = image {
                                            message.0.remove("attachments");
                                            message = message.attachment(image);
                                        }
                                        message.embed(embed)
                                    })
                                    .await
                                {
                                    eprintln!("failed to edit status feed message: {err}");
                                }
                            }
                        }
                        Err(err) => {
                            eprintln!("Failed to load edit feeds for server {guild}: {err}");
                        }
                    };

                    let webhook_feeds = WebhookFeed::all_from_guild(&db_pool, guild).await;
                    match webhook_feeds {
                        Ok(feeds) => {
                            for feed in feeds {
                                let ping = ping_or_timeout(
                                    (
                                        feed.ip.clone(),
                                        feed.port.try_into()
                                            .expect("invalid db data, port value too big"),
                                    ),
                                    PING_TIMEOUT,
                                )
                                .await;

                                let hash = hash_ping_result(&ping);

                                if let Some(last_data_hash) = feed.last_data_hash {
                                    if hash == last_data_hash {
                                        continue;
                                    }
                                }

                                if let Err(err) = query!("update webhook_feeds set last_data_hash = $1 where ip = $2 and port = $3 and webhook_id = $4;", hash, feed.ip, feed.port, feed.webhook_id).execute(&db_pool).await {
                                    eprint!("ERROR - failed to update the last seen data for a webhook feed in guild {}: {}", guild, err);
                                };

                                let (image, embed) = create_feed_embed(ping, feed.ip, feed.port);
                                if let Err(err) = send_webhook(
                                        &http,
                                        feed.webhook_id.to_u64(),
                                        &feed.webhook_token,
                                        |message| {
                                            if let Some(image) = image {
                                                message.add_file(image);
                                            }
                                            message.embed(embed)
                                        }
                                    ).await
                                {
                                    eprintln!("failed to send webhook feed message: {err}");

                                }
                            }
                        }
                        Err(err) => {
                            eprintln!("Failed to load standard feeds for server {guild}: {err}");
                        }
                    };

                }
            })
            .await
            .expect("failed to start channel feed worker");
    }

    pub async fn disable_guild_worker(
        &mut self,
        guild: i64,
    ) -> Result<(), NamedTaskPoolError<i64>> {
        if !self.running {
            return Ok(());
        }

        self.tasks.send(&guild, ShutdownSignal).await
    }
}

type EmbedBuilder =
    Box<dyn for<'b> FnOnce(&'b mut CreateEmbed) -> &'b mut CreateEmbed + std::marker::Send>;

fn create_feed_embed(
    ping: Result<(ServerPingInfo, Duration), PingError>,
    ip: String,
    port: i32,
) -> (Option<AttachmentType<'static>>, EmbedBuilder) {
    create_server_info_builder(
        ping,
        match port {
            25565 => ip,
            _ => format!("{}:{}", ip, port),
        },
    )
}

fn hash_ping_result(ping: &Result<(ServerPingInfo, Duration), PingError>) -> String {
    // this is literally just the `std::collections::hashmap` hasher but extracted
    // to prevent `std` updates from breaking the bot
    let mut hasher = FxHasher64::default();
    ping.as_ref().ok().map(|ping| &ping.0).hash(&mut hasher);
    hasher.finish().to_string()
}

async fn send_webhook<'a, F>(
    http: impl AsRef<Http>,
    webhook_id: u64,
    token: &str,
    f: F,
) -> serenity::Result<()>
where
    for<'b> F: FnOnce(&'b mut CreateMessage<'a>) -> &'b mut CreateMessage<'a>,
{
    let mut msg = CreateMessage::default();
    f(&mut msg);
    let map = hashmap_to_json_map(msg.0);

    if msg.2.is_empty() {
        http.as_ref()
            .execute_webhook(webhook_id, token, false, &map)
            .await?;
    } else {
        http.as_ref()
            .execute_webhook_with_files(webhook_id, token, false, msg.2, &map)
            .await?;
    };

    Ok(())
}
