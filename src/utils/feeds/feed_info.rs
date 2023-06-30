use crate::models::feeds::{EditFeed, StandardFeed};

use super::generic::Feed;

/// Provides an interface for accessing information
/// that is available from every type of feed.
pub trait FeedInfo: Send + Sync {
    fn id(&self) -> i32;
    fn channel_id(&self) -> i64;
    fn guild_id(&self) -> i64;
    fn address(&self) -> &str;
    fn port(&self) -> i32;
    fn webhook_id(&self) -> Option<i64>;
    fn address_string(&self) -> String {
        format!("{}:{}", self.address(), self.port())
    }
}

impl FeedInfo for Feed {
    fn id(&self) -> i32 {
        match self {
            Self::Standard(feed) => feed.id,
            Self::Edit(feed) => feed.id,
        }
    }

    fn channel_id(&self) -> i64 {
        match self {
            Self::Standard(feed) => feed.channel_id,
            Self::Edit(feed) => feed.channel_id,
        }
    }

    fn guild_id(&self) -> i64 {
        match self {
            Self::Standard(feed) => feed.guild_id,
            Self::Edit(feed) => feed.guild_id,
        }
    }

    fn address(&self) -> &str {
        match self {
            Self::Standard(feed) => &feed.ip,
            Self::Edit(feed) => &feed.ip,
        }
    }

    fn port(&self) -> i32 {
        match self {
            Self::Standard(feed) => feed.port,
            Self::Edit(feed) => feed.port,
        }
    }

    fn webhook_id(&self) -> Option<i64> {
        match self {
            Self::Standard(feed) => feed.webhook_id,
            Self::Edit(feed) => feed.webhook_id,
        }
    }
}

impl FeedInfo for StandardFeed {
    fn address(&self) -> &str {
        &self.ip
    }

    fn port(&self) -> i32 {
        self.port
    }

    fn webhook_id(&self) -> Option<i64> {
        self.webhook_id
    }

    fn id(&self) -> i32 {
        self.id
    }

    fn channel_id(&self) -> i64 {
        self.channel_id
    }

    fn guild_id(&self) -> i64 {
        self.guild_id
    }
}

impl FeedInfo for EditFeed {
    fn address(&self) -> &str {
        &self.ip
    }

    fn port(&self) -> i32 {
        self.port
    }

    fn webhook_id(&self) -> Option<i64> {
        self.webhook_id
    }

    fn id(&self) -> i32 {
        self.id
    }

    fn channel_id(&self) -> i64 {
        self.channel_id
    }

    fn guild_id(&self) -> i64 {
        self.guild_id
    }
}
