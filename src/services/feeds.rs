use super::{Service, ShutdownSignal};
use crate::{
    commands::view::{create_server_info_builder, PING_TIMEOUT},
    Bot,
};
use async_trait::async_trait;
use craftserver::models::Guild;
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
use sqlx::{query_as, PgPool};
use std::{
    backtrace::Backtrace,
    collections::HashSet,
    error::Error,
    hint::black_box,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::time::{interval, interval_at, Interval};
use tokio::{
    sync::{broadcast, mpsc::error::TryRecvError, RwLock},
    time::sleep_until,
};

pub struct FeedsService {
    db_pool: PgPool,
    tasks: NamedTaskPool<i64, ShutdownSignal>,
    running: bool,
}

pub const NAME: &str = "channel-feeds";

impl Named for FeedsService {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl Service for FeedsService {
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

fn next_tick(start_time: Instant, tick_duration: Duration) -> Instant {
    let mut next_tick_instant = start_time;
    let now = Instant::now();
    while next_tick_instant < now {
        next_tick_instant += tick_duration;
    }
    next_tick_instant
}
