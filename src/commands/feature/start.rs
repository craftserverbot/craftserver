use std::sync::Arc;

use async_trait::async_trait;
use craftserver::{CommandOptions, Named};
use serenity::{
    builder::CreateApplicationCommandOption,
    model::prelude::{
        command::CommandOptionType, interaction::application_command::ApplicationCommandInteraction,
    },
    prelude::Context,
};
use sqlx::query;

use crate::{
    commands::{CommandResponse, Subcommand},
    services::Service,
    Bot,
};

pub struct ServicesStartCommand {
    bot: Arc<Bot>,
}

const NAME: &str = "start";

impl Named for ServicesStartCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl Subcommand for ServicesStartCommand {
    fn new(bot: Arc<Bot>) -> Self {
        Self { bot }
    }

    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommandOption,
    ) -> &'a mut CreateApplicationCommandOption {
        command
            .name(NAME)
            .description("Enable a feature of the bot for the whole server")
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
    ) -> CommandResponse<'a> {
        let service = options.get("feature").unwrap().value.as_ref().unwrap();
        let service_name = service.as_str().unwrap();
        let guild_id: i64 = interaction.guild_id.unwrap().0.try_into().unwrap();

        query!(
            "delete from guild_disabled_features where guild_id = $1 and name = $2",
            guild_id,
            service_name
        )
        .execute(&self.bot.db_pool)
        .await
        .unwrap();

        // let response = match service {
        //     Some(service) => {
        //         let mut service = service.write().await;
        //         match service.stop().await {
        //             Ok(_) => format!("Successfully started the `{service_name}` feature."),
        //             Err(err) => format!("Error while starting the `{service_name}` feature: {err}"),
        //         }
        //     }
        //     None => format!(
        //         "Could not find the feature `{service_name}`. Valid features include: {}",
        //         services.all.keys().copied().collect::<Vec<_>>().join(", ")
        //     ),
        // };

        CommandResponse::Message(Box::new(|message| message.content("done")))
    }
}
