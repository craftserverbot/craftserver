use std::{collections::HashMap, sync::Arc};

use async_trait::async_trait;
use futures::future::join_all;
use ngrammatic::CorpusBuilder;
use serde::{Deserialize, Serialize};
use serenity::{client::Cache, http::Http, prelude::Context};

use crate::{models::feeds::StandardFeed, AsU64, Named};

#[derive(Debug, Serialize, Deserialize)]
pub struct FeedIdentity {
    pub address: String,
    /* : */ pub port: i32,
    /* in */ pub channel_id: i64,
}

pub trait FeedInfo: Send + Sync {
    fn address(&self) -> &str;
    fn port(&self) -> i32;
    fn channel_id(&self) -> i64;
}

impl FeedInfo for FeedIdentity {
    fn address(&self) -> &str {
        &self.address
    }
    fn channel_id(&self) -> i64 {
        self.channel_id
    }
    fn port(&self) -> i32 {
        self.port
    }
}

#[derive(Serialize, Deserialize, Debug)]
pub struct SpecificFeedIdentity {
    pub is_edit_feed: bool,
    pub webhook_id: Option<i64>,
    pub address: String,
    /* : */ pub port: i32,
    /* in */ pub channel_id: i64,
}

impl FeedInfo for SpecificFeedIdentity {
    fn address(&self) -> &str {
        &self.address
    }
    fn channel_id(&self) -> i64 {
        self.channel_id
    }
    fn port(&self) -> i32 {
        self.port
    }
}

async fn get_channel_name(
    id: u64,
    http: impl AsRef<Http>,
    cache: impl AsRef<Cache>,
) -> Option<String> {
    let channel = match cache.as_ref().guild_channel(id) {
        Some(channel) => channel,
        None => http.as_ref().get_channel(id).await.ok()?.guild().unwrap(),
    };

    Some(channel.name)
}

async fn get_feed_name<T>(
    feed: &impl FeedInfo,
    http: impl AsRef<Http>,
    cache: impl AsRef<Cache>,
) -> String {
    let channel_id = feed.channel_id().to_u64();
    let channel_name = match get_channel_name(channel_id, http, cache).await {
        Some(name) => format!("#{name}"),
        None => "#deleted-channel".to_string(),
    };

    format!("{}:{} in {}", feed.address(), feed.port(), channel_name)
}

pub async fn search_feeds<T: FeedInfo + Serialize + for<'a> Deserialize<'a> + 'static>(
    search: String,
    feed_list: Vec<T>,
    ctx: &Context,
) -> Vec<(String, String)> {
    // first we map each feed to their human-readable name and unique ID
    let feeds = feed_list.into_iter().map(|feed| {
        let http = ctx.http.clone();
        let cache = ctx.cache.clone();
        tokio::spawn(async move {
            let name = get_feed_name::<T>(&feed, http, cache).await;
            let id = bincode::serialize(&feed).unwrap();
            let id = base91::slice_encode(&id);
            let id = String::from_utf8(id).unwrap();

            let _: T = deserialize_bincode(&id).unwrap();

            (name, id)
        })
    });

    // wait for each task to finish processing
    // also convert to hashmap for easy lookup after the fuzzy search
    let mut feeds = join_all(feeds)
        .await
        .into_iter()
        .map(Result::unwrap)
        .collect::<HashMap<_, _>>();

    // now we run a fuzzy search to rank each human-readable name
    let search_results = if search.is_empty() {
        // if the user hasn't typed anything yet
        // we provide them with an overview of all feeds
        feeds.keys().cloned().collect::<Vec<_>>()
    } else {
        // otherwise we generate a search index and run a fuzzy search
        let mut corpus = CorpusBuilder::new().finish();

        for name in feeds.keys() {
            corpus.add_text(name);
        }

        corpus
            // 0 threshold means we get as many results as possible
            .search(&search, 0.0)
            .into_iter()
            .map(|result| result.text)
            .collect::<Vec<_>>()
    };

    // finally we can use our hashmap from earlier to get the unique ID back
    search_results
        .into_iter()
        .map(|name| {
            let id = feeds.remove(&name).unwrap();
            (name, id)
        })
        .collect()
}

pub fn deserialize_bincode<T>(data: &str) -> bincode::Result<T>
where
    T: for<'de> Deserialize<'de>,
{
    let binary = base91::slice_decode(data.as_bytes());
    bincode::deserialize(&binary)
}
