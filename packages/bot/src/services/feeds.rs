use std::{
    env,
    error::Error,
    fmt::Debug,
    panic::AssertUnwindSafe,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use craftserver_models::{
    feeds::{generic::Feed, AddressPortModel},
    history::HistoricalData,
};
use futures::{FutureExt, TryStreamExt};
use serenity::{http::Http, prelude::Context};
use snafu::{Backtrace, Snafu};
use sqlx::PgPool;
use tokio::time::sleep_until;

use super::Service;
use crate::utils::{
    feeds::{embed::FeedEmbed, RunnableFeed},
    Named,
};

#[derive(Debug, Snafu)]
#[snafu(display("Attempted to start a feed worker to handle guild {guild}, but there's no info about it in the database."))]
struct MissingGuildError {
    guild: i64,
    backtrace: Backtrace,
}

pub struct FeedsService {
    db_pool: PgPool,
    shutdown_signal: Option<Arc<AtomicBool>>,
}

impl FeedsService {
    pub fn new(db_pool: PgPool) -> Self {
        Self {
            db_pool,
            shutdown_signal: None,
        }
    }

    async fn dispatch_feeds_at_address(
        address: (String, u16),
        bedrock: bool,
        http: Arc<Http>,
        db_pool: &PgPool,
    ) -> sqlx::Result<()> {
        let Ok(mut embed) = AssertUnwindSafe(FeedEmbed::new_from_address(
            address.clone(),
            bedrock,
            db_pool,
        ))
        .catch_unwind()
        .await
        else {
            return Ok(());
        };
        embed.add_statistics(db_pool).await?;
        let embed = Arc::new(embed);
        let mut feeds = Feed::all_with_address(bedrock, address, db_pool);
        while let Some(feed) = feeds.try_next().await? {
            let embed = embed.clone();
            let http = http.clone();
            let db_pool = db_pool.clone();

            // spawn a short-lived task to catch panics
            if let Err(join_err) = tokio::spawn(async move {
                if let Err(err) = feed.update(&embed, &http, &db_pool, false).await {
                    eprintln!("error: failed to update feed: {:#?}", err);
                }
            })
            .await
            {
                eprintln!("error: panic while updating feed: {}", join_err);
                sentry::capture_error(&join_err);
            };
        }
        Ok(())
    }

    async fn dispatch_feeds_of_type(
        bedrock: bool,
        http: Arc<Http>,
        db_pool: &PgPool,
    ) -> sqlx::Result<()> {
        let mut all_adresses = Feed::all_addresses_and_ports(bedrock, db_pool);
        while let Some(address) = all_adresses.try_next().await? {
            Self::dispatch_feeds_at_address(address, bedrock, http.clone(), db_pool).await?;
        }
        Ok(())
    }

    async fn dispatch_all_feeds(http: Arc<Http>, db_pool: &PgPool) -> sqlx::Result<()> {
        Self::dispatch_feeds_of_type(true, http.clone(), db_pool).await?;
        Self::dispatch_feeds_of_type(false, http.clone(), db_pool).await?;
        HistoricalData::clean_old_data(db_pool).await?;
        Ok(())
    }
}

pub const NAME: &str = "status-feeds";

impl Named for FeedsService {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

impl Service for FeedsService {
    fn start(&mut self, ctx: &Context) -> Result<(), Box<dyn Error>> {
        if self.shutdown_signal.is_some() {
            // no-op, starting again would make it impossible to shut down the worker
            return Ok(());
        }

        let http = ctx.http.clone();
        let db_pool = self.db_pool.clone();
        let shutdown_signal = Arc::new(AtomicBool::new(false));
        self.shutdown_signal = Some(shutdown_signal.clone());

        println!("info: starting feed worker");

        tokio::spawn(async move {
            let mut next_tick = Instant::now();

            loop {
                sleep_until(next_tick.into()).await;

                if shutdown_signal.load(Ordering::Relaxed) {
                    return;
                }

                let tick_duration = env::var("FEED_UPDATE_INTERVAL")
                    .ok()
                    .and_then(|var| var.parse::<f64>().ok())
                    .and_then(|mins| Duration::try_from_secs_f64(mins * 60.0).ok());

                let result = if let Some(tick_duration) = tick_duration {
                    next_tick += tick_duration;
                    Self::dispatch_all_feeds(http.clone(), &db_pool).await
                } else {
                    eprintln!("error: invalid FEED_UPDATE_INTERVAL, shutting down feed worker");
                    sentry::capture_message("Invalid FEED_UPDATE_INTERVAL", sentry::Level::Error);
                    break;
                };

                if let Err(err) = result {
                    eprintln!("error: failed to dispatch feeds: {err}");
                    sentry::capture_error(&err);
                }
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

impl Drop for FeedsService {
    fn drop(&mut self) {
        self.stop().unwrap();
    }
}
