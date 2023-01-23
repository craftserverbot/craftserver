use super::{Service, ShutdownSignal};
use crate::commands::view::{create_server_info_builder, PING_TIMEOUT};
use async_trait::async_trait;
use craftserver::{
    models::{EditFeed, Guild, UpdateFeed},
    task_pool::{NamedTaskPool, NamedTaskPoolError},
    AsI64, DurationExt, GuildFeature, Named,
};
use elytra_ping::ping_or_timeout;
use serenity::{
    builder::CreateEmbed,
    http::Http,
    model::prelude::{AttachmentType, ChannelId},
    prelude::Context,
};
use sqlx::{query_as, PgPool};
use std::{
    backtrace::Backtrace,
    error::Error,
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

                    let disabled_features: Vec<GuildFeature> = guild_info.get_disabled_features(&db_pool).await;

                    if !disabled_features.contains(&GuildFeature::StandardFeeds) {
                        let standard_feeds = UpdateFeed::all_from_guild(&db_pool, guild).await;
                    match standard_feeds {
                        Ok(feeds) => {
                            for feed in feeds {
                                let (channel_id, image, embed) = build_feed_message(feed.channel_id, feed.ip, feed.port).await;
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
                    }

                    if !disabled_features.contains(&GuildFeature::EditFeeds) {
                        let edit_feeds = EditFeed::all_from_guild(&db_pool, guild).await;
                    match edit_feeds {
                        Ok(feeds) => {
                            for feed in feeds {
                                let Some(message_id) = feed.message_id else {
                                    continue;
                                };
                                let message_id: u64 = message_id.try_into().expect("invalid message id in database");

                                let (channel_id, image, embed) = build_feed_message(feed.channel_id, feed.ip, feed.port).await;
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
                    }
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

async fn build_feed_message(
    channel_id: i64,
    ip: String,
    port: i32,
) -> (
    serenity::model::id::ChannelId,
    Option<AttachmentType<'static>>,
    Box<dyn for<'b> FnOnce(&'b mut CreateEmbed) -> &'b mut CreateEmbed + std::marker::Send>,
) {
    let channel_id: u64 = channel_id
        .try_into()
        .expect("invalid db data, negative channel id");
    let channel_id: ChannelId = channel_id.into();

    let ping = ping_or_timeout(
        (
            ip.clone(),
            port.try_into()
                .expect("invalid db data, port value too big"),
        ),
        PING_TIMEOUT,
    )
    .await;

    let (image, embed) = create_server_info_builder(
        ping,
        match port {
            25565 => ip,
            _ => format!("{}:{}", ip, port),
        },
    );

    (channel_id, image, embed)
}
