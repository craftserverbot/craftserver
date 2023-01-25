use std::{collections::HashMap, sync::Arc};

use async_trait::async_trait;
use craftserver::{create_command_options, CommandOptions, Named};
use futures::future::join_all;
use ngrammatic::CorpusBuilder;
use serde::{Deserialize, Serialize};
use serenity::{
    builder::CreateApplicationCommandOption,
    model::prelude::{
        command::CommandOptionType,
        interaction::{
            application_command::ApplicationCommandInteraction,
            autocomplete::AutocompleteInteraction,
        },
    },
    prelude::Context,
};

use crate::{
    commands::{AutocompleteResponse, Subcommand},
    Bot,
};

use self::{edit_feed::FeedDeleteEditFeedCommand, standard_feed::FeedDeleteStandardFeedCommand};

use super::CommandResponse;

mod edit_feed;
mod standard_feed;
mod webhook_feed;

const NAME: &str = "delete";

pub struct FeedDeleteCommand {
    pub bot: Arc<Bot>,
    pub subcommands: HashMap<&'static str, Box<dyn Subcommand>>,
}

impl Named for FeedDeleteCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl Subcommand for FeedDeleteCommand {
    fn new(bot: Arc<Bot>) -> Self {
        Self {
            bot: bot.clone(),
            subcommands: Self::get_subcommands(bot),
        }
    }

    fn subcommands(bot: Arc<Bot>) -> Vec<Box<dyn Subcommand>> {
        vec![
            Box::new(FeedDeleteStandardFeedCommand::new(bot.clone())),
            Box::new(FeedDeleteEditFeedCommand::new(bot)),
        ]
    }

    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommandOption,
    ) -> &'a mut CreateApplicationCommandOption {
        command
            .name(NAME)
            .description("Delete a feed from a channel")
            .kind(CommandOptionType::SubCommandGroup);

        for subcommand in self.subcommands.values() {
            command.create_sub_option(|option| subcommand.register(option));
        }

        command
    }

    async fn run<'a>(
        &self,
        ctx: &Context,
        interaction: &'a ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        let subcommand_data = *options.values().next().unwrap();
        let subcommand = self
            .subcommands
            .get(&subcommand_data.name.as_ref())
            .expect("invalid subcommand");

        subcommand
            .run(
                ctx,
                interaction,
                create_command_options(&subcommand_data.options),
            )
            .await
    }

    async fn autocomplete<'a>(
        &self,
        ctx: &Context,
        interaction: &'a AutocompleteInteraction,
        options: CommandOptions<'a>,
    ) -> Option<AutocompleteResponse> {
        let subcommand_data = *options.values().next().unwrap();
        let subcommand = self.subcommands.get(&subcommand_data.name.as_ref())?;

        subcommand
            .autocomplete(
                ctx,
                interaction,
                create_command_options(&subcommand_data.options),
            )
            .await
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct FeedIdentity(String, /* : */ i32, /* in */ i64);

pub async fn search_feeds(
    search: String,
    feed_list: Vec<FeedIdentity>,
    ctx: &Context,
) -> Vec<(String, String)> {
    // first we map each feed to their human-readable name and unique ID
    let feeds = feed_list.into_iter().map(|feed| {
        let http = ctx.http.clone();
        let cache = ctx.cache.clone();
        tokio::spawn(async move {
            let channel_id = feed.2.try_into().expect("negative channel id");
            let channel = match cache.guild_channel(channel_id) {
                Some(channel) => channel,
                None => http
                    .get_channel(channel_id)
                    .await
                    .expect("failed to fetch channel")
                    .guild()
                    .unwrap(),
            };

            (
                format!("{}:{} in #{}", feed.0, feed.1, channel.name),
                serde_json::to_string(&feed).unwrap(),
            )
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
