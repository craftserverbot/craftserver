use std::sync::Arc;

use async_trait::async_trait;
use craftserver::{CommandOptions, Named};
use rand::seq::SliceRandom;
use serenity::{
    builder::CreateApplicationCommand,
    model::prelude::interaction::application_command::ApplicationCommandInteraction,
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
            .description("View credits information about the bot")
    }

    async fn run<'a>(
        &self,
        _ctx: &Context,
        _interaction: &'a ApplicationCommandInteraction,
        _options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        Some(CommandResponse::Message(Box::new(|message| {
            message.embed(|embed| {
                let versions = BotVersions::get();
                embed.title("CraftServer").description("CraftServer is an experimental bot for viewing the status of any public Minecraft: Java Edition server. Use the `/view` command to ping a server.")
                    .field("Version Info", format!("CraftServer: {}\nElytra Ping: {}\nLunar Client server mappings: {}", versions.craftserver, versions.elytra_ping, versions.server_mappings), false)
                    .footer(|footer| footer.text(format!("Fun fact: {}", SPLASHES.choose(&mut rand::thread_rng()).unwrap())))
            })
        })))
    }
}

#[derive(Debug)]
struct BotVersions {
    pub craftserver: String,
    pub elytra_ping: String,
    pub server_mappings: String,
}

impl BotVersions {
    pub fn get() -> Self {
        Self {
            craftserver: format!("{} ({})", env!("craftserver_VERSION"), env!("GIT_REF")),
            elytra_ping: format!(
                "{} ({})",
                env!("elytra-ping_VERSION"),
                env!("elytra_ping_GIT_REF")
            ),
            server_mappings: server_mappings::VERSION.to_string(),
        }
    }
}
