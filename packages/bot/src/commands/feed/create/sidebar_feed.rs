use std::sync::Arc;

use crate::utils::{
    feeds::{
        embed::{parse_address, FeedEmbed},
        sidebar::SidebarFeedComponentExt,
    },
    CommandOptions, CommandOptionsExt, Named, INVALID_AUTOCOMPLETION,
};
use async_trait::async_trait;
use craftserver_models::{
    feeds::sidebar::{SidebarFeed, SidebarFeedComponent},
    GuildItemModel,
};
use craftserver_utils::AsI64;
use serenity::{
    builder::CreateApplicationCommandOption,
    model::prelude::{
        command::CommandOptionType,
        interaction::application_command::ApplicationCommandInteraction, ChannelType,
    },
    prelude::Context,
};
use sqlx::query;
use strum::{EnumMessage, IntoEnumIterator};

use super::CommandResponse;
use crate::{commands::Subcommand, Bot};

const NAME: &str = "sidebar-feed";

pub struct FeedCreateSidebarFeedCommand {
    pub bot: Arc<Bot>,
}

impl Named for FeedCreateSidebarFeedCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl Subcommand for FeedCreateSidebarFeedCommand {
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
            .description("Create a voice channel whose name monitors a server's status")
            .create_sub_option(|option| {
                option
                    .name("address")
                    .description("The IP address of the server")
                    .kind(CommandOptionType::String)
                    .required(true)
            })
            .create_sub_option(|option| {
                option
                    .name("component")
                    .description("The part of the server that this status feed monitors")
                    .kind(CommandOptionType::String)
                    .required(true);

                for style in SidebarFeedComponent::iter() {
                    let serialized: &'static str = (&style).into();
                    option.add_string_choice(style.get_message().unwrap(), serialized);
                }
                option
            })
            .create_sub_option(|option| {
                option
                    .name("bedrock")
                    .description("Is this a Bedrock Edition server?")
                    .kind(CommandOptionType::Boolean)
            })
            .create_sub_option(|option| {
                option
                    .name("category")
                    .description("The channel category to place the status feed in")
                    .kind(CommandOptionType::Channel)
                    .channel_types(&[ChannelType::Category])
            })
    }

    async fn run<'a>(
        &self,
        ctx: &Context,
        interaction: &'a ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        let address_string = options.get_string("address").unwrap();
        let Ok(component) = options
            .get_from_str::<SidebarFeedComponent>("component")
            .transpose()
            .unwrap()
        else {
            return Some(INVALID_AUTOCOMPLETION.into());
        };
        let bedrock = options.get_bool("bedrock").unwrap_or(false);
        let category_id = options.get_snowflake("category");

        let server_id = interaction.guild_id.expect("must be run in a server");

        let total_sidebar_feeds =
            SidebarFeed::all_ids_in_guild(server_id.0.to_i64(), &self.bot.db_pool)
                .await
                .unwrap()
                .len();

        if total_sidebar_feeds >= 5 {
            return Some(":x: You can only have up to 5 sidebar feeds per server.".into());
        }

        let parsed_address = parse_address(&address_string, bedrock);

        let embed = FeedEmbed::new_from_address(parsed_address.clone(), bedrock).await;
        let channel_name = component.display(&embed);

        let interaction = interaction.clone();
        let bot = self.bot.clone();
        let ctx = ctx.clone();
        tokio::spawn(async move {
            let channel = server_id
                .create_channel(&ctx, |channel| {
                    channel.name(channel_name).kind(ChannelType::Voice);
                    if let Some(category_id) = category_id {
                        channel.category(category_id);
                    }
                    channel
                })
                .await;
            let Ok(channel) = channel else {
                interaction
                    .create_followup_message(&ctx, |message| {
                        message.content(
                            ":x: Couldn't create a channel - check my permissions and try again.",
                        )
                    })
                    .await
                    .unwrap();
                return;
            };

            let port: i32 = parsed_address.1.into();
            query!(
                "insert into sidebar_feeds (ip, port, channel_id, guild_id, component, is_bedrock) \
                values ($1, $2, $3, $4, $5, $6);",
                parsed_address.0,
                port,
                channel.id.0.to_i64(),
                server_id.0.to_i64(),
                component as SidebarFeedComponent,
                bedrock,
            )
            .execute(&bot.db_pool)
            .await
            .unwrap();

            println!("New sidebar feed for {address_string}");

            interaction
                .create_followup_message(&ctx, |message| {
                    message.content(format!(
                        ":white_check_mark: Created a sidebar status \
                    feed for `{address_string}`: <#{}>",
                        channel.id
                    ))
                })
                .await
                .unwrap();
        });

        Some(CommandResponse::Defer)
    }
}
