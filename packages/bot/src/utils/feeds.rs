//! Utilities for interacting with feeds, including searching for feeds and creating display names.

use std::collections::HashMap;

use futures::future::join_all;
use ngrammatic::CorpusBuilder;
use serde::Deserialize;
use serenity::prelude::*;

use self::{
    feed_info::FeedInfo,
    generic::{Feed, FeedReference},
};

pub mod feed_info;
pub mod generic;

pub async fn search_feeds(
    search: String,
    feed_list: Vec<Feed>,
    ctx: &Context,
) -> Vec<(String, String)> {
    // first we map each feed to their human-readable name and unique ID
    let feeds = feed_list.into_iter().map(|feed| {
        let ctx = ctx.clone();
        tokio::spawn(async move {
            let name = feed.display_name(ctx).await;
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
