use std::{
    env,
    error::Error,
    fmt::{Debug, Display},
    panic::AssertUnwindSafe,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use discordlist::DiscordlistClient;
use futures::FutureExt;
use serenity::prelude::Context;
use snafu::{Backtrace, Snafu};
use tokio::time::sleep_until;
use topgg::NewStats;

use super::Service;
use crate::utils::Named;

#[derive(Debug, Snafu)]
#[snafu(display("Attempted to start a feed worker to handle guild {guild}, but there's no info about it in the database."))]
struct MissingGuildError {
    guild: i64,
    backtrace: Backtrace,
}

#[derive(Debug, Default)]
pub struct ServerListService {
    shutdown_signal: Option<Arc<AtomicBool>>,
}

impl ServerListService {
    async fn post_stats(dlist: &DiscordlistClient, topgg: &topgg::Client, guild_count: u64) {
        let dlist_result = dlist.set_guild_count(guild_count).await;
        let stats = NewStats::count_based(guild_count, None);
        // let topgg_result = topgg.post_stats(stats).await;

        if let Err(err) = dlist_result {
            eprintln!("error: failed to update guild counts: {err}");
            sentry::capture_error(&err);
        }

        // if let Err(err) = topgg_result {
        // eprintln!("error: failed to update guild counts: {err}");
        // sentry::capture_error(&err);
        // }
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

        let mut bot_id = ctx.cache.current_user_id().0;
        if let Ok(bot_id_override) = env::var("SERVER_LIST_BOT_ID") {
            bot_id = bot_id_override
                .parse()
                .expect("SERVER_LIST_BOT_ID should be a valid u64");
        }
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

                    _ = AssertUnwindSafe(Self::post_stats(
                        &dlist_client,
                        &topgg_client,
                        cache.guild_count() as u64,
                    ))
                    .catch_unwind()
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
