use std::{str::FromStr, sync::Arc};

use async_trait::async_trait;
use craftserver::{models::get_guild_disabled_features, CommandOptions, GuildFeature, Named};
use serenity::{
    builder::CreateApplicationCommandOption,
    model::prelude::{
        command::CommandOptionType, interaction::application_command::ApplicationCommandInteraction,
    },
    prelude::Context,
};
use sqlx::query;
use strum::{EnumMessage, IntoEnumIterator};

use crate::{
    commands::{CommandResponse, Subcommand},
    services::Service,
    Bot,
};

pub struct FeatureListCommand {
    bot: Arc<Bot>,
}

const NAME: &str = "list";

impl Named for FeatureListCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl Subcommand for FeatureListCommand {
    fn new(bot: Arc<Bot>) -> Self {
        Self { bot }
    }

    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommandOption,
    ) -> &'a mut CreateApplicationCommandOption {
        command
            .name(NAME)
            .description("List features of CraftServer that can be toggled for the whole server")
            .kind(CommandOptionType::SubCommand)
    }

    async fn run<'a>(
        &self,
        ctx: &Context,
        interaction: &'a ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        let guild_id: i64 = interaction.guild_id.unwrap().0.try_into().unwrap();
        let disabled_features = get_guild_disabled_features(&self.bot.db_pool, guild_id).await;

        Some(CommandResponse::Message(Box::new(|message| {
            message.embed(move |embed| {
                embed.title("Features").description(format!(
                    "Moderators can enable or disable certain features of CraftServer. Access to slash commands can be controlled directly through Discord's server settings menu.\n\n{}",
                    GuildFeature::iter()
                        .map(|feature| {
                            let is_enabled = !disabled_features.contains(&feature);
                            format!(
                                "{} → **{}** are {} in this server (`{}`)",
                                if is_enabled {
                                    ":green_square:"
                                } else {
                                    ":yellow_square:"
                                },
                                feature.get_message().unwrap(),
                                if is_enabled { "enabled" } else { "disabled" },
                                feature.to_string()
                            )
                        })
                        .collect::<Vec<String>>()
                        .join("\n")
                ))
            })
        })))
    }
}
