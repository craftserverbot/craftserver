//! Utilities for interacting with feeds, including searching for feeds and creating display names.

use std::collections::HashMap;

use futures::future::join_all;
use ngrammatic::CorpusBuilder;
use serde::Deserialize;
use serenity::{client::Cache, http::Http, prelude::Context};

use crate::AsU64;

use self::{
    feed_info::FeedInfo,
    generic::{Feed, FeedReference},
};

pub mod feed_info;
pub mod generic;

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

async fn get_feed_name(
    feed: &impl FeedInfo,
    http: impl AsRef<Http>,
    cache: impl AsRef<Cache>,
) -> String {
    let channel_id = feed.channel_id().to_u64();
    let channel_name = match get_channel_name(channel_id, http, cache).await {
        Some(name) => format!("#{name}"),
        None => "#deleted-channel".to_string(),
    };

    format!("{} in {}", feed.address_string(), channel_name)
}

pub async fn search_feeds(
    search: String,
    feed_list: Vec<Feed>,
    ctx: &Context,
) -> Vec<(String, String)> {
    // first we map each feed to their human-readable name and unique ID
    let feeds = feed_list.into_iter().map(|feed| {
        let http = ctx.http.clone();
        let cache = ctx.cache.clone();
        tokio::spawn(async move {
            let name = get_feed_name(&feed, http, cache).await;
            let serialized = bincode::serialize(&FeedReference::from(feed)).unwrap();
            let ref_string = String::from_utf8(base91::slice_encode(&serialized)).unwrap();

            (name, ref_string)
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
