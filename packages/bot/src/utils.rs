use std::{env, str::FromStr, sync::OnceLock};

use craftserver_utils::{AsI64, AsU64};
use dashmap::DashMap;
use serde_json::Value;
use serenity::{builder::CreateComponents, http::Http, model::prelude::component::ButtonStyle};

use crate::CommandOptions;

pub mod feeds;
pub mod string;

pub static WEBHOOK_TOKEN_CACHE: OnceLock<DashMap<i64, String>> = OnceLock::new();

pub async fn get_webhook_token(http: impl AsRef<Http>, id: i64) -> Option<String> {
    let cache = WEBHOOK_TOKEN_CACHE.get_or_init(DashMap::new);
    match cache.get(&id) {
        Some(token) => Some(token.to_owned()),
        None => http
            .as_ref()
            .get_webhook(id.to_u64())
            .await
            .ok()
            .and_then(|webhook| webhook.token),
    }
}

pub fn add_support_server_button(components: &mut CreateComponents) -> &mut CreateComponents {
    if let Ok(support_server) = env::var("SUPPORT_SERVER") {
        components.create_action_row(|action_row| {
            action_row.create_button(|button| {
                button
                    .label("Support Server")
                    .url(support_server)
                    .style(ButtonStyle::Link)
            })
        });
    }
    components
}

pub trait CommandOptionsExt<'a> {
    fn get_value(&'a self, name: &str) -> Option<&'a Value>;
    fn get_str(&'a self, name: &str) -> Option<&'a str> {
        self.get_value(name).and_then(|value| value.as_str())
    }
    fn get_string(&'a self, name: &str) -> Option<String> {
        self.get_str(name).map(|s| s.to_owned())
    }
    fn get_from_str<T>(&'a self, name: &str) -> Result<Option<T>, T::Err>
    where
        T: FromStr,
    {
        self.get_str(name).map(|s| s.parse()).transpose()
    }
    fn get_snowflake(&'a self, name: &str) -> Option<u64> {
        self.get_from_str::<u64>(name).ok().flatten()
    }
    fn get_snowflake_i64(&'a self, name: &str) -> Option<i64> {
        self.get_snowflake(name).map(|id| id.to_i64())
    }
    fn get_bool(&'a self, name: &str) -> Option<bool> {
        self.get_value(name).and_then(|value| value.as_bool())
    }
}

impl<'a> CommandOptionsExt<'a> for CommandOptions<'a> {
    fn get_value(&self, name: &str) -> Option<&Value> {
        self.get(name).and_then(|option| option.value.as_ref())
    }
}
