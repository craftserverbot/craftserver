use std::hash::{Hash, Hasher};

use async_trait::async_trait;
use craftserver_models::feeds::standard::StandardFeed;
use elytra_ping::ServerPingInfo;
use hashers::fx_hash::FxHasher64;
use sqlx::{query, PgPool};

#[async_trait]
pub trait StandardFeedExt {
    /// Check if the status of this feed has changed since the last time it was checked
    ///
    /// If it has, the new status's hash is stored in the database
    async fn check_hash(
        &self,
        db_pool: &PgPool,
        force_update: bool,
        status: Option<&ServerPingInfo>,
    ) -> bool;
}

#[async_trait]
impl StandardFeedExt for StandardFeed {
    async fn check_hash(
        &self,
        db_pool: &PgPool,
        force_update: bool,
        status: Option<&ServerPingInfo>,
    ) -> bool {
        let mut hasher = FxHasher64::default();
        status.hash(&mut hasher);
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
