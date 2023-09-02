use std::{
    env,
    error::Error,
    fmt::Debug,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use crate::utils::{
    feeds::{embed::FeedEmbed, RunnableFeed},
    Named,
};
use craftserver_models::feeds::{generic::Feed, AddressPortModel};
use discordlist::DiscordlistClient;
use futures::TryStreamExt;
use serenity::{cache, http::Http, prelude::Context};
use snafu::{Backtrace, Snafu};
use sqlx::PgPool;
use tokio::time::sleep_until;
use topgg::NewStats;

use super::Service;

#[derive(Debug, Snafu)]
#[snafu(display("Attempted to start a feed worker to handle guild {guild}, but there's no info about it in the database."))]
struct MissingGuildError {
    guild: i64,
    backtrace: Backtrace,
}

pub struct ServerListService {
    db_pool: PgPool,
    shutdown_signal: Option<Arc<AtomicBool>>,
}

impl ServerListService {
    pub fn new(db_pool: PgPool) -> Self {
        Self {
            db_pool,
            shutdown_signal: None,
        }
    }

    async fn post_stats(dlist: &DiscordlistClient, topgg: &topgg::Client, guild_count: u64) {
        let dlist_result = dlist.set_guild_count(guild_count).await;
        let stats = NewStats::count_based(guild_count, None);
        let topgg_result = topgg.post_stats(stats).await;

        if let Err(err) = dlist_result {
            eprintln!("error: failed to update guild counts: {err}");
            sentry::capture_error(&err);
        }

        if let Err(err) = topgg_result {
            eprintln!("error: failed to update guild counts: {err}");
            sentry::capture_error(&err);
        }
    }
}

pub const NAME: &str = "server-list";

impl Named for ServerListService {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

impl Service for ServerListService {
    fn start(&mut self, ctx: &Context) -> Result<(), Box<dyn Error>> {
        if self.shutdown_signal.is_some() {
            return Ok(());
        }

        let shutdown_signal = Arc::new(AtomicBool::new(false));
        self.shutdown_signal = Some(shutdown_signal.clone());

        let bot_id = ctx.cache.current_user_id().0;
        let cache = ctx.cache.clone();

        tokio::spawn(async move {
            let dist_token =
                env::var("DISCORDLIST_TOKEN").expect("DISCORDLIST_TOKEN should be set");
            let dlist_client = DiscordlistClient::new(dist_token, bot_id, Duration::from_secs(5))
                .expect("bot should have a valid TLS configuration");

            let topgg_token = env::var("TOPGG_TOKEN").expect("TOPGG_TOKEN should be set");
            let topgg_client = topgg::Client::new(topgg_token);

            let mut next_tick = Instant::now();

            loop {
                sleep_until(next_tick.into()).await;

                if shutdown_signal.load(Ordering::Relaxed) {
                    return;
                }

                let tick_duration = env::var("GUILD_UPDATE_INTERVAL")
                    .ok()
                    .and_then(|var| var.parse::<f64>().ok())
                    .and_then(|mins| Duration::try_from_secs_f64(mins * 60.0).ok());

                if let Some(tick_duration) = tick_duration {
                    next_tick += tick_duration;

                    Self::post_stats(&dlist_client, &topgg_client, cache.guild_count() as u64)
                        .await;
                } else {
                    eprintln!(
                        "error: invalid GUILD_UPDATE_INTERVAL, shutting down guild count worker"
                    );
                    sentry::capture_message("Invalid GUILD_UPDATE_INTERVAL", sentry::Level::Error);
                    break;
                };
            }
        });

        Ok(())
    }

    fn stop(&mut self) -> Result<(), Box<dyn Error>> {
        if let Some(shutdown_signal) = self.shutdown_signal.take() {
            shutdown_signal.store(true, Ordering::Relaxed);
        }

        Ok(())
    }
}

impl Drop for ServerListService {
    fn drop(&mut self) {
        self.stop().unwrap();
    }
}
