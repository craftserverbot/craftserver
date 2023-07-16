use std::{env, sync::Arc};

use async_trait::async_trait;
use craftserver::{get_version_string, CommandOptions, Named};
use indoc::indoc;
use rand::seq::SliceRandom;
use serenity::{
    builder::CreateApplicationCommand,
    model::prelude::{
        component::ButtonStyle, interaction::application_command::ApplicationCommandInteraction,
    },
    prelude::Context,
};

use super::{CommandInfo, CommandResponse};
use crate::Bot;

const NAME: &str = "bot-info";

pub struct BotInfoCommand {
    bot: Arc<Bot>,
}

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
    fn new(bot: Arc<Bot>) -> Self {
        Self { bot }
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
        ctx: &Context,
        _interaction: &'a ApplicationCommandInteraction,
        _options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        let stats = vec![
            ("Server Count", ctx.cache.guild_count().to_string()),
            (
                "Uptime",
                format!("<t:{}:R>", self.bot.start_time.timestamp()),
            ),
        ]
        .into_iter()
        .map(|(name, value)| format!("{}: {}", name, value))
        .collect::<Vec<_>>()
        .join("\n");

        Some(CommandResponse::Message(Box::new(|message| {
            message.embed(|embed| {
                let description = indoc! {"
                View live information about your favorite Minecraft: Java Edition servers, directly from Discord. Use the `/view` command to ping a server.
                "};
                embed.title("CraftServer").description(description)
                    .field("Version Info", get_version_string(), false)
                    .field("Statistics", stats, false)
                    .footer(|footer| footer.text(format!("Fun fact: {}", SPLASHES.choose(&mut rand::thread_rng()).unwrap())))
            });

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
