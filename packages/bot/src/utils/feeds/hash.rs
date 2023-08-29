use std::hash::Hasher;

use async_trait::async_trait;
use craftserver_models::feeds::{sidebar::SidebarFeed, standard::StandardFeed, FeedInfo};
use hashers::fx_hash::FxHasher64;
use sqlx::{query, PgPool, QueryBuilder};

#[async_trait]
pub trait HashedFeed: FeedInfo {
    #[must_use]
    fn last_data_hash(&self) -> Option<&str>;
    /// Check if the feed needs to be updated by using `validator`
    /// to compare the previous ping with the latest.
    ///
    /// See also: [`FeedEmbedVariant::hash`]
    async fn check_hash<'a>(
        &self,
        db_pool: &PgPool,
        force_update: bool,
        comparator: Box<dyn for<'b> FnOnce(&'b mut Box<dyn Hasher + Send>) + Send + 'a>,
    ) -> bool {
        let mut hasher: Box<dyn Hasher + Send> = Box::<FxHasher64>::default();
        comparator(&mut hasher);
        let hash = hasher.finish().to_string();

        if let Some(last_data_hash) = self.last_data_hash() {
            if hash == last_data_hash {
                return force_update;
            }
        }

        let mut query = QueryBuilder::new("update ");
        query.push(self.table_name());
        query.push(" set last_data_hash = ");
        query.push_bind(hash);
        query.push(" where id = ");
        query.push_bind(self.id());
        query.build().execute(db_pool).await.unwrap();

        true
    }
}

#[async_trait]
impl HashedFeed for StandardFeed {
    fn last_data_hash(&self) -> Option<&str> {
        self.last_data_hash.as_deref()
    }
}

#[async_trait]
impl HashedFeed for SidebarFeed {
    fn last_data_hash(&self) -> Option<&str> {
        self.last_data_hash.as_deref()
    }
}
