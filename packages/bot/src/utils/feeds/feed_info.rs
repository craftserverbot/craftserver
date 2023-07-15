use async_trait::async_trait;
use serenity::http::CacheHttp;

use super::generic::Feed;
use crate::{
    models::feeds::{EditFeed, StandardFeed},
    utils::string::Utf8Truncate,
    AsU64,
};

/// Provides an interface for accessing information
/// that is available from every type of feed.
#[async_trait]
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

    async fn channel_name(&self, ctx: impl CacheHttp) -> Result<String, serenity::Error> {
        let id = self.channel_id().to_u64();
        let channel = match ctx.cache().and_then(|cache| cache.guild_channel(id)) {
            Some(channel) => channel,
            None => ctx.http().get_channel(id).await?.guild().unwrap(),
        };

        Ok(channel.name)
    }

    async fn display_name(&self, ctx: impl CacheHttp) -> String {
        let channel_fragment = match self.channel_name(&ctx).await {
            Ok(name) => format!(" in #{name}"),
            Err(_) => " in #deleted-channel".to_string(),
        };

        let remaining_chars = 100 - channel_fragment.len();
        let mut name_fragment = self.address_string();
        name_fragment.utf8_truncate(remaining_chars);

        format!("{name_fragment}{channel_fragment}")
    }
}

#[async_trait]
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

#[async_trait]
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

#[async_trait]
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
