use async_trait::async_trait;
use craftserver_models::feeds::FeedInfo;
use craftserver_utils::AsU64;
use serenity::http::CacheHttp;

use crate::utils::string::Utf8Truncate;

/// Extra functions for [`FeedInfo`] that make API calls.
#[async_trait]
pub trait FeedInfoExt {
    #[must_use]
    async fn channel_name(&self, ctx: impl CacheHttp) -> serenity::Result<String>;
    #[must_use]
    async fn display_name(&self, ctx: impl CacheHttp) -> String;
}

#[async_trait]
impl<T: FeedInfo> FeedInfoExt for T {
    async fn channel_name(&self, ctx: impl CacheHttp) -> serenity::Result<String> {
        let id = self.channel_id().to_u64();
        let channel = match ctx.cache().and_then(|cache| cache.guild_channel(id)) {
            Some(channel) => channel,
            None => ctx.http().get_channel(id).await?.guild().unwrap(),
        };

        Ok(channel.name)
    }

    async fn display_name(&self, ctx: impl CacheHttp) -> String {
        let channel_fragment = if self.uses_messages() {
            match self.channel_name(&ctx).await {
                Ok(name) => format!(" in #{name}"),
                Err(_) => " in #deleted-channel".to_string(),
            }
        } else {
            match self.channel_name(&ctx).await {
                Ok(name) => format!(" (#{name})"),
                Err(_) => " (#deleted-channel)".to_string(),
            }
        };

        let remaining_chars = 100 - channel_fragment.len();
        let mut name_fragment = self.address_string();
        name_fragment.utf8_truncate(remaining_chars);

        format!("{name_fragment}{channel_fragment}")
    }
}
