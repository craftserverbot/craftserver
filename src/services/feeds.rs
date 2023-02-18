use super::{Service, ShutdownSignal};
use crate::commands::view::{create_server_info_builder, PING_TIMEOUT};
use async_trait::async_trait;
use craftserver::{
    models::{
        feeds::{EditFeed, StandardFeed},
        Guild,
    },
    task_pool::{NamedTaskPool, NamedTaskPoolError},
    AsI64, AsU64, DurationExt, Named,
};
use dashmap::DashMap;
use elytra_ping::{ping_or_timeout, PingError, ServerPingInfo};
use hashers::fx_hash::FxHasher64;
use once_cell::sync::OnceCell;
use serde_json::to_value;
use serenity::{
    builder::{CreateEmbed, CreateMessage, EditMessage},
    http::{
        multipart::Multipart,
        request::{Request, RequestBuilder},
        routing::RouteInfo,
        Http,
    },
    json::hashmap_to_json_map,
    model::prelude::{AttachmentType, ChannelId, Message},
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

pub static WEBHOOK_TOKEN_CACHE: OnceCell<DashMap<i64, String>> = OnceCell::new();

async fn get_webhook_token(http: impl AsRef<Http>, id: i64) -> Option<String> {
    let cache = WEBHOOK_TOKEN_CACHE.get_or_init(DashMap::new);
    match cache.get(&id) {
        Some(token) => Some(token.to_owned()),
        None => http
            .as_ref()
            .get_webhook(id.to_u64())
            .await
            .ok()
            .and_then(|webhook| webhook.token),
    }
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

                                // this is literally just the `std::collections::hashmap` hasher but extracted
                                // to prevent `std` updates from breaking the bot
                                let mut hasher = FxHasher64::default();
                                ping.as_ref().ok().map(|ping| &ping.0).hash(&mut hasher);
                                let hash = hasher.finish().to_string();

                                if let Some(last_data_hash) = feed.last_data_hash {
                                    if hash == last_data_hash {
                                        continue;
                                    }
                                }

                                if let Err(err) = query!("update standard_feeds set last_data_hash = $1 where ip = $2 and port = $3 and channel_id = $4;", hash, feed.ip, feed.port, feed.channel_id).execute(&db_pool).await {
                                    eprint!("ERROR - failed to update the last seen data for an update feed in guild {}: {}", guild, err);
                                };

                                let (image, embed) = create_feed_embed(ping, feed.ip, feed.port);

                                if let Some(webhook_id) = feed.webhook_id {
                                    let token = get_webhook_token(&http, webhook_id).await;
                                    if let Some(token) = token {
                                        if let Err(err) = send_webhook(&http, webhook_id.to_u64(), &token, |mut message: &mut CreateMessage| {
                                            if let Some(image) = image {
                                                message = message.add_file(image);
                                            }
                                            message.embed(embed)
                                        }).await {
                                            eprintln!("failed to send webhook status feed message: {err}");
                                        }
                                    }
                                } else if let Err(err) = channel_id
                                    .send_message(&http, |mut message: &mut CreateMessage| {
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

                                if let Some(webhook_id) = feed.webhook_id {
                                    let token = get_webhook_token(&http, webhook_id).await;
                                    if let Some(token) = token {
                                        if let Err(err) = edit_webhook(&http, webhook_id.to_u64(), &token, message_id, |mut message| {
                                            if let Some(image) = image {
                                                message.0.remove("attachments");
                                                message = message.attachment(image);
                                            }
                                            message.embed(embed)
                                        }).await {
                                            eprintln!("failed to send webhook status feed message: {err}");
                                        }
                                    }
                                } else if let Err(err) = channel_id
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

pub fn create_feed_embed(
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

pub async fn send_webhook<'a, F>(
    http: impl AsRef<Http>,
    webhook_id: u64,
    token: &str,
    f: F,
) -> serenity::Result<Message>
where
    for<'b> F: FnOnce(&'b mut CreateMessage<'a>) -> &'b mut CreateMessage<'a>,
{
    let mut msg = CreateMessage::default();
    f(&mut msg);
    let map = hashmap_to_json_map(msg.0);

    let message = if msg.2.is_empty() {
        http.as_ref()
            .execute_webhook(webhook_id, token, true, &map)
            .await?
    } else {
        http.as_ref()
            .execute_webhook_with_files(webhook_id, token, true, msg.2, &map)
            .await?
    }
    .unwrap();

    Ok(message)
}

async fn edit_webhook<'a, F>(
    http: impl AsRef<Http>,
    webhook_id: u64,
    token: &str,
    message_id: u64,
    f: F,
) -> serenity::Result<()>
where
    for<'b> F: FnOnce(&'b mut EditMessage<'a>) -> &'b mut EditMessage<'a>,
{
    let mut msg = EditMessage::default();
    f(&mut msg);
    let map = hashmap_to_json_map(msg.0);

    if msg.1.is_empty() {
        http.as_ref()
            .edit_webhook_message(webhook_id, token, message_id, &map)
            .await?;
    } else {
        let mut request = RequestBuilder::new(RouteInfo::EditWebhookMessage {
            token,
            webhook_id,
            message_id,
        });
        request.multipart(Some(Multipart {
            files: msg.1.into_iter().map(Into::into).collect(),
            payload_json: Some(to_value(map)?),
            fields: vec![],
        }));
        http.as_ref().fire::<Message>(request.build()).await?;
    };

    Ok(())
}
