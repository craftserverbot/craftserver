use std::{collections::HashMap, sync::Arc};

use async_trait::async_trait;
use craftserver::{CommandOptions, Named, INVALID_REQUEST};
use futures::future::join_all;
use ngrammatic::CorpusBuilder;
use serde_json::json;
use serenity::{
    builder::CreateApplicationCommandOption,
    model::prelude::{
        command::CommandOptionType,
        interaction::{
            application_command::ApplicationCommandInteraction,
            autocomplete::AutocompleteInteraction,
        },
        ChannelType,
    },
    prelude::Context,
};
use sqlx::query;

use crate::{
    commands::{view::parse_address, AutocompleteResponse, Subcommand},
    Bot,
};

use super::{search_feeds, CommandResponse, FeedIdentity};

const NAME: &str = "standard-feed";

pub struct FeedDeleteStandardFeedCommand {
    pub bot: Arc<Bot>,
}

impl Named for FeedDeleteStandardFeedCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl Subcommand for FeedDeleteStandardFeedCommand {
    fn new(bot: Arc<Bot>) -> Self {
        Self { bot }
    }

    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommandOption,
    ) -> &'a mut CreateApplicationCommandOption {
        command
            .name(NAME)
            .kind(CommandOptionType::SubCommand)
            .description("Delete a standard-style status feed in a channel")
            .create_sub_option(|option| {
                option
                    .name("feed")
                    .description("The feed that will be deleted")
                    .kind(CommandOptionType::String)
                    .required(true)
                    .set_autocomplete(true)
            })
    }

    async fn run<'a>(
        &self,
        _ctx: &Context,
        interaction: &'a ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        let options: FeedIdentity =
            serde_json::from_str(options["feed"].value.as_ref().unwrap().as_str().unwrap())
                .expect("invalid feed");

        let address = options.0;
        let port = options.1;
        let channel_id = options.2;

        let address_string = format!("{}:{}", address, port);

        let server_id: i64 = interaction
            .guild_id
            .expect("must be run in a server")
            .0
            .try_into()
            .expect("id too big to store");

        let query_result = query!(
            "delete from update_feeds where ip = $1 and port = $2 and channel_id = $3 and guild_id = $4;",
            address,
            port,
            channel_id,
            server_id
        )
        .execute(&self.bot.db_pool)
        .await;

        match query_result {
            Err(err) => {
                eprintln!("Failed to delete channel feed: {err}");
                Some(CommandResponse::Message(Box::new(move |message| {
                    message.content(
                        "Your feed couldn't be deleted. Contact doinkythederp if this continues."
                            .to_string(),
                    )
                })))
            }
            Ok(query_result) => {
                println!("Deleted status feed for {address_string}");

                Some(CommandResponse::Message(Box::new(move |message| {
                    message.content(if query_result.rows_affected() == 0 {
                        format!(
                        ":x: Couldn't find any standard-style feed for `{}` in <#{}>. Use `/feed list` to view available feeds.",
                        &address_string, channel_id
                    )
                    } else {format!(
                        ":wastebasket: Deleted a standard-style feed for `{}` in <#{}>",
                        &address_string, channel_id
                    ) })
                })))
            }
        }
    }

    async fn autocomplete<'a>(
        &self,
        ctx: &Context,
        interaction: &'a AutocompleteInteraction,
        options: CommandOptions<'a>,
    ) -> Option<AutocompleteResponse> {
        let feed_option = options.get("feed")?;

        if feed_option.focused {
            let search = feed_option
                .value
                .as_ref()
                .and_then(|value| value.as_str())
                .map(|value| value.to_string())?;

            let server_id: i64 = interaction
                .guild_id
                .expect("must be run in a server")
                .0
                .try_into()
                .expect("id too big to store");

            let all_feeds: Vec<FeedIdentity> = query!(
                "select ip, port, channel_id from update_feeds where guild_id = $1;",
                server_id
            )
            .fetch_all(&self.bot.db_pool)
            .await
            .expect("failed to fetch feeds")
            .into_iter()
            .map(|row| FeedIdentity(row.ip, row.port, row.channel_id))
            .collect();

            let search_results = search_feeds(search, all_feeds, ctx).await;

            return Some(Box::new(move |autocomplete| {
                for (name, id) in search_results.into_iter() {
                    autocomplete.add_string_choice(name, id);
                }
                autocomplete
            }));
        }

        None
    }
}
