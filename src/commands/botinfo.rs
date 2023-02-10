use std::{env, sync::Arc};

use async_trait::async_trait;
use craftserver::{get_version_string, CommandOptions, Named};
use rand::seq::SliceRandom;
use serenity::{
    builder::CreateApplicationCommand,
    model::prelude::{
        component::ButtonStyle, interaction::application_command::ApplicationCommandInteraction,
    },
    prelude::Context,
};

use crate::Bot;

use super::{CommandInfo, CommandResponse};

const NAME: &str = "bot-info";

pub struct BotInfoCommand;

impl Named for BotInfoCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

const SPLASHES: &[&str] = &[
    "June 30th is international friendship day.",
    "Minecraft was released in 2011.",
    "You can play of Minecraft Classic at https://classic.minecraft.net",
    "China has its own version of Minecraft.",
    "Infinity is one of the rarest enchantments.",
    "CraftServer is a Discord bot, not a Minecraft bot.",
    "Minecraft: Education Edition has a type of potion called Cures.",
    "There are Minecraft LEGOs, but no LEGOs in Minecraft.",
];

#[async_trait]
impl CommandInfo for BotInfoCommand {
    fn new(_bot: Arc<Bot>) -> Self {
        Self
    }

    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommand,
    ) -> &'a mut CreateApplicationCommand {
        command
            .name(NAME)
            .description("View basic information about the bot")
    }

    async fn run<'a>(
        &self,
        _ctx: &Context,
        _interaction: &'a ApplicationCommandInteraction,
        _options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        Some(CommandResponse::Message(Box::new(|message| {
            message.embed(|embed| {
                embed.title("CraftServer").description("CraftServer is an experimental bot for viewing the status of any public Minecraft: Java Edition server. Use the `/view` command to ping a server.")
                    .field("Version Info", get_version_string(), false)
                    .footer(|footer| footer.text(format!("Fun fact: {}", SPLASHES.choose(&mut rand::thread_rng()).unwrap())))
            });

            panic!("uh oh");

            if let Ok(support_server) = env::var("SUPPORT_SERVER") {
                message.components(|components| {
                    components.create_action_row(|action_row| {
                        action_row.create_button(|button| {
                            button
                                .label("Support Server")
                                .url(support_server)
                                .style(ButtonStyle::Link)
                        })
                    })
                });
            }

            message
        })))
    }
}
