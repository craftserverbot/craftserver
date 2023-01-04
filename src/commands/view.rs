use std::borrow::Cow;
use std::collections::HashMap;
use std::time::Duration;

use async_trait::async_trait;
use craftserver::{CommandOptions, INVALID_REQUEST};
use lazy_static::lazy_static;
use minecraft_slp::{ping_or_timeout, PingError};
use regex::{Regex, RegexBuilder};
use serenity::model::prelude::command::CommandOptionType;
use serenity::model::prelude::interaction::application_command::CommandDataOption;
use serenity::utils::Color;
use serenity::{builder::CreateApplicationCommand, model::prelude::AttachmentType};

use super::{CommandInfo, CommandResponse};

const NAME: &str = "view";

pub struct ViewCommand;

#[async_trait]
impl CommandInfo for ViewCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }

    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommand,
    ) -> &'a mut CreateApplicationCommand {
        command
            .name(NAME)
            .description("View information about a Minecraft server")
            .create_option(|option| {
                option
                    .name("address")
                    .description("Server's IP address")
                    .kind(CommandOptionType::String)
                    .required(true)
            })
    }

    async fn run<'a>(&self, options: CommandOptions<'a>) -> CommandResponse<'a> {
        let Some(address_string) = options.get("address").and_then(|opt| opt.value.as_ref().and_then(|value| value.as_str()).map(|value| value.to_string())) else {
            return CommandResponse::Message(Box::new(|message| {
                    message.content(INVALID_REQUEST.to_string())
                }))
        };

        let (address, port) = match split_address(&address_string) {
            Some(value) => value,
            None => (address_string.clone(), 25565),
        };

        const PACK_PNG_URL: &str = "https://packpng.com/static/pack.png";

        let ping = ping_or_timeout((address, port), Duration::from_secs(2)).await;
        match ping {
            Ok(ping) => {
                println!("{:?} {:?}", ping.0, ping.1);
                CommandResponse::Message(Box::new(move |mut message| {
                    let mut has_image = false;

                    if let Some(image_url) = ping.0.favicon {
                        if let Some(image) = decode_image(&image_url) {
                            message = message.add_file(AttachmentType::Bytes {
                                data: Cow::Owned(image),
                                filename: "favicon.png".to_string(),
                            });
                            has_image = true;
                        }
                    }

                    message.embed(|mut embed| {
                        embed = embed
                            .title(address_string)
                            .footer(|footer| footer.text(format!("Ping: {}ms", ping.1.as_millis())))
                            .color(Color::KERBAL)
                            .field("Status", ":green_circle: Online", true);

                        if let Some(players) = ping.0.players {
                            embed = embed.field(
                                "Players",
                                format!("{}/{}", players.online, players.max),
                                true,
                            )
                        }

                        if has_image {
                            embed = embed.thumbnail("attachment://favicon.png");
                        }

                        if let Some(version) = ping.0.version {
                            embed = embed.field("Version", version.name, false);
                        }

                        if let Some(description) = ping.0.description {
                            let text = match description.extra {
                                Some(text) => text.to_markdown(),
                                None => description.text,
                            };
                            let text = format!("```ansi\n{}\n```", format_code_to_ansi(text));
                            embed = embed.description(text);
                        }

                        embed
                    })
                }))
            }
            Err(PingError::Parse(err)) => CommandResponse::Message(Box::new(|message| {
                message.embed(move |mut embed| {
                    embed = embed
                    .title(address_string)
                    .color(Color::GOLD)
                    .field("Status", ":green_circle: Online", false)
                    .field(
                        "Warning",
                        "The server appears to be online, but is incompatible with CraftServer.",
                        false,
                    )
                    .thumbnail(PACK_PNG_URL);

                    if std::env::var("DEBUG").is_ok() {
                        embed = embed.field(
                            "Debug Details",
                            format!("{err} (`{}`)", format!("{:?}", err).replace('`', "'")),
                            false,
                        );
                    }

                    embed
                })
            })),
            Err(_) => CommandResponse::Message(Box::new(|message| {
                message.embed(move |embed| embed.title(address_string).color(Color::DARK_RED).field("Status", ":red_circle: Offline", false).field("Troubleshooting", "1. Check if the server is online.\n2. Older versions of the game may be incompatible.\n3. If you're sure everything's correct, send doinkythederp a DM.", false).thumbnail(PACK_PNG_URL))
            })),
        }
    }
}

fn split_address(full_address: &str) -> Option<(String, u16)> {
    let mut address_parts = full_address.rsplit(':');
    let port = address_parts.next()?.parse().ok()?;
    let address = address_parts.rev().collect::<String>();
    Some((address, port))
}

fn decode_image(image_url: &str) -> Option<Vec<u8>> {
    const IMAGE_BASE: &str = "data:image/png;base64,";
    let image_url = image_url.strip_prefix(IMAGE_BASE)?;
    let image = base64::decode(image_url).ok()?;
    Some(image)
}

fn format_code_to_ansi(mut text: String) -> String {
    lazy_static! {
        static ref BASE_FORMATS: Vec<(String, String)> = vec![
            ('0', "30"),
            ('1', "34"),
            ('2', "32"),
            ('3', "36"),
            ('4', "31"),
            ('5', "35"),
            ('6', "33"),
            ('7', "37"),
            ('8', "90"),
            ('9', "94"),
            ('a', "92"),
            ('b', "96"),
            ('c', "91"),
            ('d', "95"),
            ('e', "93"),
            ('f', "97"),
        ]
        .into_iter()
        .map(|(code, ansi)| (format!("§{code}"), format!("\x1B[0m\x1B[0;{ansi}m")))
        .collect();
        static ref PERSISTANT_FORMATS: Vec<(String, String)> =
            vec![('l', "1"), ('m', "9"), ('n', "4"), ('o', "3"), ('r', "0")]
                .into_iter()
                .map(|(code, ansi)| (format!("§{code}"), format!("\x1B[{ansi}m")))
                .collect();
        static ref UNUSED_FORMATS: Vec<(String, String)> = vec!['k']
            .into_iter()
            .map(|code| (code.to_string(), String::new()))
            .collect();
    }

    let formats = BASE_FORMATS
        .iter()
        .chain(PERSISTANT_FORMATS.iter())
        .chain(UNUSED_FORMATS.iter());

    for (code, ansi) in formats {
        text = text.replace(code, ansi);
    }

    text = text.replace('`', "\u{200b}`");

    lazy_static! {
        static ref LEADING_WHITESPACE: Regex =
            RegexBuilder::new("^\\s+").multi_line(true).build().unwrap();
    }

    text = LEADING_WHITESPACE.replace_all(&text, "").to_string();

    text
}
