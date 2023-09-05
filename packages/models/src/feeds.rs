use async_trait::async_trait;
use craftserver_utils::AsU16;
use futures::stream::BoxStream;

use crate::IdModel;

pub mod edit;
pub mod generic;
pub mod sidebar;
pub mod standard;

/// Provides an interface for accessing information
/// that is available from every type of feed.
#[async_trait]
pub trait FeedInfo: Send + Sync {
    fn id(&self) -> i32;
    fn channel_id(&self) -> i64;
    fn guild_id(&self) -> i64;
    fn host(&self) -> &str;
    fn port(&self) -> i32;
    fn webhook_id(&self) -> Option<i64>;
    /// Returns whether or not this feed uses Discord messages to convey status.
    fn uses_messages(&self) -> bool;
    fn is_bedrock(&self) -> bool;
    fn address_string(&self) -> String {
        format!("{}:{}", self.host(), self.port())
    }
    /// Returns the name of the database table that stores this feed.
    fn table_name(&self) -> &'static str;

    fn address(&self) -> (String, u16) {
        (self.host().to_owned(), self.port().to_u16())
    }
}

pub trait AddressPortModel: IdModel {
    fn all_addresses_and_ports(
        bedrock: bool,
        db_pool: &Self::DbPool,
    ) -> BoxStream<'_, sqlx::Result<(String, u16)>>;
    fn all_with_address(
        bedrock: bool,
        address: (String, u16),
        db_pool: &Self::DbPool,
    ) -> BoxStream<'_, sqlx::Result<Self>>
    where
        Self: Sized;
}
