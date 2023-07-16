use std::sync::OnceLock;

use craftserver_utils::AsU64;
use dashmap::DashMap;
use serenity::http::Http;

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
