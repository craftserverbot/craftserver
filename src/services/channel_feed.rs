use std::{
    collections::HashSet,
    error::Error,
    hint::black_box,
    sync::Arc,
    time::{Duration, Instant},
};

use async_trait::async_trait;
use craftserver::{models::UpdateFeed, DurationExt, Named};
use minecraft_slp::ping_or_timeout;
use serenity::{
    model::prelude::{ChannelId, GuildId},
    prelude::Context,
};
use sqlx::PgPool;
use tokio::sync::RwLock;
use tokio::time::{interval, interval_at, Interval};

use crate::commands::view::{create_server_info_builder, PING_TIMEOUT};

use super::Service;

pub struct ChannelFeedService {
    db_pool: PgPool,
    listened_guilds: HashSet<i64>,
    shutdown_handle: Option<Arc<RwLock<bool>>>,
}

impl ChannelFeedService {
    pub fn new(db_pool: PgPool) -> Self {
        Self {
            db_pool,
            listened_guilds: HashSet::new(),
            shutdown_handle: None,
        }
    }
}

const NAME: &str = "channel-feed";

impl Named for ChannelFeedService {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl Service for ChannelFeedService {
    async fn start(&mut self, ctx: &Context) -> Result<(), Box<dyn Error>> {
        let guilds = UpdateFeed::all_guilds(&self.db_pool).await?;
        let shutdown_handle = Arc::new(RwLock::new(false));
        self.shutdown_handle = Some(shutdown_handle.clone());

        for guild in guilds {
            let shutdown_handle = shutdown_handle.clone();
            let http = ctx.http.clone();
            let db_pool = self.db_pool.clone();

            tokio::spawn(async move {
                // println!("debug: created feed worker for server {guild}");

                // TODO: implement me
                let fast_updates = black_box(true);

                const FAST_UPDATE_TIME: u64 = 1;
                const NORMAL_UPDATE_TIME: u64 = 20;

                let interval_duration = Duration::from_mins(if fast_updates {
                    FAST_UPDATE_TIME
                } else {
                    NORMAL_UPDATE_TIME
                });
                let mut interval = interval(interval_duration);

                loop {
                    interval.tick().await;

                    let should_shutdown = *shutdown_handle.read().await;
                    if should_shutdown {
                        break;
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
            });

            self.listened_guilds.insert(guild);
        }

        Ok(())
    }

    async fn stop(&mut self) -> Result<(), Box<dyn Error>> {
        if let Some(handle) = self.shutdown_handle.clone() {
            *(handle.write().await) = true;
        }

        Ok(())
    }
}
