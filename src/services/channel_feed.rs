use crate::{
    commands::view::{create_server_info_builder, PING_TIMEOUT},
    Bot,
};
use async_trait::async_trait;
use craftserver::{
    models::UpdateFeed,
    task_pool::{NamedTaskPool, NamedTaskPoolError},
    DurationExt, Named,
};
use minecraft_slp::ping_or_timeout;
use serenity::{
    http::Http,
    model::prelude::{ChannelId, GuildId},
    prelude::Context,
};
use sqlx::PgPool;
use std::{
    collections::HashSet,
    error::Error,
    hint::black_box,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{broadcast, mpsc::error::TryRecvError, RwLock};
use tokio::time::{interval, interval_at, Interval};

use super::Service;

#[derive(Debug, Clone)]
struct ShutdownSignal;

pub struct ChannelFeedService {
    db_pool: PgPool,
    tasks: NamedTaskPool<i64, ShutdownSignal>,
    running: bool,
}

pub const NAME: &str = "channel-feed";

impl Named for ChannelFeedService {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl Service for ChannelFeedService {
    async fn start(&mut self, ctx: &Context) -> Result<(), Box<dyn Error>> {
        let guilds = UpdateFeed::all_guilds(&self.db_pool).await?;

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

impl ChannelFeedService {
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
                // println!("debug: created feed worker for server {guild}");

                // TODO: implement me
                let fast_updates = black_box(false);

                const FAST_UPDATE_TIME: u64 = 1; // FIXME: should be longer at some point
                const NORMAL_UPDATE_TIME: u64 = 20;

                let interval_duration = Duration::from_mins(if fast_updates {
                    FAST_UPDATE_TIME
                } else {
                    NORMAL_UPDATE_TIME
                });
                let mut interval = interval(interval_duration);

                loop {
                    interval.tick().await;

                    // shutdown if a signal has been recieved
                    match rx.try_recv() {
                        Err(TryRecvError::Empty) => {}
                        _ => break,
                    }

                    let feeds = UpdateFeed::all_from_guild(&db_pool, guild).await;

                    match feeds {
                        Ok(feeds) => {
                            for feed in feeds {
                                // println!("debug: activating feed for {}", &feed.ip);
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
                        }
                        Err(err) => {
                            eprintln!("Failed to load channel feeds for server {guild}: {err}");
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
