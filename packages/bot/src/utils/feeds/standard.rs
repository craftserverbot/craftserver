use std::hash::Hasher;

use async_trait::async_trait;
use craftserver_models::feeds::standard::StandardFeed;
use hashers::fx_hash::FxHasher64;
use sqlx::{query, PgPool};

#[async_trait]
pub trait StandardFeedExt {
    /// Check if the feed needs to be updated by using `validator`
    /// to compare the previous ping with the latest.
    ///
    /// See also: [`FeedEmbedVariant::hash`]
    async fn check_hash<'a>(
        &self,
        db_pool: &PgPool,
        force_update: bool,
        comparator: Box<dyn for<'b> FnOnce(&'b mut Box<dyn Hasher + Send>) + Send + 'a>,
    ) -> bool;
}

#[async_trait]
impl StandardFeedExt for StandardFeed {
    async fn check_hash<'a>(
        &self,
        db_pool: &PgPool,
        force_update: bool,
        comparator: Box<dyn for<'b> FnOnce(&'b mut Box<dyn Hasher + Send>) + Send + 'a>,
    ) -> bool {
        let mut hasher: Box<dyn Hasher + Send> = Box::<FxHasher64>::default();
        comparator(&mut hasher);
        let hash = hasher.finish().to_string();

        if let Some(last_data_hash) = &self.last_data_hash {
            if &hash == last_data_hash {
                return force_update;
            }
        }

        let update_feed_result =
                query!("update standard_feeds set last_data_hash = $1 where ip = $2 and port = $3 and channel_id = $4;", hash, self.ip, self.port, self.channel_id)
                    .execute(db_pool)
                    .await;
        if let Err(err) = update_feed_result {
            eprint!("ERROR - failed to update the last seen data for a feed: {err}");
            sentry::with_scope(
                |scope| {
                    scope.set_extra("feed", format!("{self:?}").into());
                },
                || sentry::capture_error(&err),
            );
        }

        true
    }
}
