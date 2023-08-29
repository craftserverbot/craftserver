use std::sync::Arc;

use crate::utils::{
    add_support_server_button, get_version_string, CommandOptions, CommandOptionsExt, Named,
};
use async_trait::async_trait;
use psutil::{cpu::CpuPercentCollector, memory};
use rand::seq::SliceRandom;
use serenity::{
    builder::CreateApplicationCommand,
    model::prelude::{
        command::CommandOptionType, interaction::application_command::ApplicationCommandInteraction,
    },
    prelude::Context,
};
use tokio::sync::RwLock;

use super::{CommandInfo, CommandResponse};
use crate::Bot;

const NAME: &str = "bot-info";

pub struct BotInfoCommand {
    bot: Arc<Bot>,
    cpu_load: RwLock<CpuPercentCollector>,
}

impl Named for BotInfoCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

const SPLASHES: &[&str] = &[
    "June 30th is international friendship day.",
    "Minecraft was released in 2011.",
    "You can play a version of Minecraft Classic at https://classic.minecraft.net",
    "China has its own version of Minecraft.",
    "Infinity is one of the rarest enchantments.",
    "CraftServer is a Discord bot, not a Minecraft bot.",
    "Minecraft: Education Edition has a type of potion called Cures.",
    "There are Minecraft LEGOs, but no LEGOs in Minecraft.",
    "The creeper was a mistake.",
    "Minecraft was officially released on November 18, 2011.",
    "There are more than 18 quintillion possible Minecraft worlds.",
    "The world border is 30 million blocks from spawn.",
    "It would take about 54 days to walk to Minecraft's world border.",
    "Minecraft is the best-selling video game of all time.",
    "Minecraft: Pi Edition is a modified Pocket Edition alpha version",
    "The Nether is 1/8 the size of the overworld.",
];

#[async_trait]
impl CommandInfo for BotInfoCommand {
    fn new(bot: Arc<Bot>) -> Self {
        Self {
            bot,
            cpu_load: RwLock::new(CpuPercentCollector::new().unwrap()),
        }
    }

    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommand,
    ) -> &'a mut CreateApplicationCommand {
        command
            .name(NAME)
            .description("View basic information about the bot")
            .create_option(|opt| {
                opt.name("verbose")
                    .description("Show extra technical information")
                    .kind(CommandOptionType::Boolean)
            })
    }

    async fn run<'a>(
        &self,
        ctx: &Context,
        _interaction: &'a ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        let verbose = options.get_bool("verbose").unwrap_or(false);

        macro_rules! kv_list {
            ($vec:expr) => {
                $vec.into_iter()
                    .map(|(name, value)| format!("{}: {}", name, value))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
        }

        let stats = vec![
            ("Server Count", ctx.cache.guild_count().to_string()),
            (
                "Uptime",
                format!("<t:{}:R>", self.bot.start_time.timestamp()),
            ),
        ];

        let resources = vec![
            (
                "CPU Load",
                format!("{:.0}%", self.cpu_load.write().await.cpu_percent().unwrap()),
            ),
            (
                "Memory Load",
                format!("{:.0}%", memory::virtual_memory().unwrap().percent()),
            ),
        ];

        Some(CommandResponse::Message(Box::new(move |message| {
            message.embed(|embed| {
                let description = "View live information about your favorite \
                    Minecraft: Java Edition servers, directly from Discord. \
                    Use the `/view` command to ping a server.";

                if verbose {
                    embed
                        .field("Statistics", kv_list!(stats), false)
                        .field("Resources", kv_list!(resources), false)
                        .field("Version Info", get_version_string(), false);
                }

                embed
                    .title("CraftServer")
                    .description(description)
                    .footer(|footer| {
                        footer.text(format!(
                            "Fun fact: {}",
                            SPLASHES.choose(&mut rand::thread_rng()).unwrap()
                        ))
                    })
            });

            message.components(add_support_server_button);

            message
        })))
    }
}
