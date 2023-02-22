use super::{Service, ShutdownSignal};
use async_trait::async_trait;
use craftserver::{
    models::{
        feeds::{EditFeed, StandardFeed, PING_TIMEOUT, WEBHOOK_TOKEN_CACHE},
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
    env,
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
                                // yes, this await-in-loop is on purpose
                                // when i wrote it my logic was "to avoid spamming servers"
                                // however maybe it would be good to just cache ping results
                                if let Err(err) = feed.run(&http, &db_pool, false).await {
                                    if env::var("DEBUG").is_ok() {
                                        eprintln!("Failed to update standard feed: {err}");
                                    }
                                };
                            }
                        }
                        Err(err) => {
                            eprintln!("Failed to load standard feeds for server {guild}: {err}");
                            sentry::with_scope(
                                |scope| {
                                    scope.set_extra("guild", guild.into());
                                },
                                || sentry::capture_error(&err),
                            );
                        }
                    };


                    let edit_feeds = EditFeed::all_from_guild(&db_pool, guild).await;
                    match edit_feeds {
                        Ok(feeds) => {
                            for feed in feeds {
                                if let Err(err) = feed.run(&http, &db_pool).await {
                                    if env::var("DEBUG").is_ok() {
                                        eprintln!("Failed to update edit feed: {err}");
                                    }
                                };
                            }
                        }
                        Err(err) => {
                            eprintln!("Failed to load edit feeds for server {guild}: {err}");
                            sentry::with_scope(
                                |scope| {
                                    scope.set_extra("guild", guild.into());
                                },
                                || sentry::capture_error(&err),
                            );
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
