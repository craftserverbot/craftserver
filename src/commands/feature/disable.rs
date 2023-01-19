use std::{str::FromStr, sync::Arc};

use async_trait::async_trait;
use craftserver::{CommandOptions, GuildFeature, Named};
use serenity::{
    builder::CreateApplicationCommandOption,
    model::prelude::{
        command::CommandOptionType, interaction::application_command::ApplicationCommandInteraction,
    },
    prelude::Context,
};
use sqlx::query;
use strum::EnumMessage;

use crate::{
    commands::{CommandResponse, Subcommand},
    services::Service,
    Bot,
};

pub struct FeatureDisableCommand {
    bot: Arc<Bot>,
}

const NAME: &str = "disable";

impl Named for FeatureDisableCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl Subcommand for FeatureDisableCommand {
    fn new(bot: Arc<Bot>) -> Self {
        Self { bot }
    }

    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommandOption,
    ) -> &'a mut CreateApplicationCommandOption {
        command
            .name(NAME)
            .description("Advanced: Disable a feature of the bot for the whole server")
            .kind(CommandOptionType::SubCommand)
            .create_sub_option(|option| {
                option
                    .name("feature")
                    .description("The name of the feature")
                    .kind(CommandOptionType::String)
                    .required(true)
            })
    }

    async fn run<'a>(
        &self,
        ctx: &Context,
        interaction: &'a ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        let feature_opt = options.get("feature").unwrap().value.as_ref().unwrap();
        let feature_name = feature_opt.as_str().unwrap();
        let guild_id: i64 = interaction.guild_id.unwrap().0.try_into().unwrap();

        let response = if let Ok(feature) = GuildFeature::from_str(feature_name) {
            query!(
                "insert into guild_disabled_features (guild_id, name) values ($1, $2);",
                guild_id,
                feature_name
            )
            .execute(&self.bot.db_pool)
            .await
            .unwrap();

            format!(
                ":yellow_square: → Disabled **{}** for your server (`{}`)",
                feature.get_message().unwrap(),
                feature_name
            )
        } else {
            format!(
                ":x: Couldn't find any feature named `{feature_name}`. Use the `/feature list` command for more information"
            )
        };

        Some(CommandResponse::Message(Box::new(|message| {
            message.content(response)
        })))
    }
}
