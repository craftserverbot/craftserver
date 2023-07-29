use async_trait::async_trait;
use craftserver_utils::AsU16;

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
    fn address_string(&self) -> String {
        format!("{}:{}", self.host(), self.port())
    }

    fn address(&self) -> (String, u16) {
        (self.host().to_owned(), self.port().to_u16())
    }
}
