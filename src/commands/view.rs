use async_trait::async_trait;
use craftserver::{CommandOptions, Named, INVALID_REQUEST};
use elytra_ping::{ping_or_timeout, PingError, ServerPingInfo};
use lazy_static::lazy_static;
use regex::{Regex, RegexBuilder};
use serenity::builder::{CreateEmbed, CreateInteractionResponseData, CreateMessage};
use serenity::model::prelude::command::CommandOptionType;
use serenity::model::prelude::interaction::application_command::{
    ApplicationCommandInteraction, CommandDataOption,
};
use serenity::model::prelude::InteractionResponseType;
use serenity::prelude::Context;
use serenity::utils::Color;
use serenity::{builder::CreateApplicationCommand, model::prelude::AttachmentType};
use server_mappings::get_pretty_name;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::select;
use tokio::sync::Mutex;
use tokio::time::sleep;

use crate::Bot;

use super::{CommandInfo, CommandResponse};

const NAME: &str = "view";

pub struct ViewCommand;

impl Named for ViewCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl CommandInfo for ViewCommand {
    fn new(_bot: Arc<Bot>) -> Self {
        Self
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

    async fn run<'a>(
        &self,
        ctx: &Context,
        interaction: &'a ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        let Some(address_string) = options.get("address").and_then(|opt| opt.value.as_ref().and_then(|value| value.as_str()).map(|value| value.to_string())) else {
            return Some(CommandResponse::Message(Box::new(|message| {
                    message.content(INVALID_REQUEST.to_string())
                })))
        };

        #[derive(PartialEq, Eq)]
        enum ResponseState {
            None,
            Deferred,
            Responded,
        }

        let response_state = Arc::new(Mutex::new(ResponseState::None));

        {
            let http = ctx.http.clone();
            let interaction = interaction.clone();
            let response_state = response_state.clone();
            tokio::spawn(async move {
                let (address, port) = parse_address(&address_string);
                let ping = ping_or_timeout((address, port), PING_TIMEOUT).await;

                let mut response_state = response_state.lock().await;
                let should_follow_up = *response_state == ResponseState::Deferred;
                *response_state = ResponseState::Responded;
                drop(response_state);

                let (image, embed) = create_server_info_builder(ping, address_string);

                if should_follow_up {
                    interaction
                        .create_followup_message(http, |mut message| {
                            if let Some(image) = image {
                                message = message.add_file(image);
                            }

                            message.embed(embed)
                        })
                        .await
                        .expect("failed to follow up view command");
                } else {
                    interaction
                        .create_interaction_response(http, |response| {
                            response
                                .kind(InteractionResponseType::ChannelMessageWithSource)
                                .interaction_response_data(|mut message| {
                                    if let Some(image) = image {
                                        message = message.add_file(image);
                                    }

                                    message.embed(embed)
                                })
                        })
                        .await
                        .expect("failed to respond to view command");
                }
            });
        }

        sleep(Duration::from_secs(2)).await;

        {
            let mut response_state = response_state.lock().await;
            if *response_state == ResponseState::None {
                *response_state = ResponseState::Deferred;
                Some(CommandResponse::Defer)
            } else {
                None
            }
        }
    }
}

pub const PING_TIMEOUT: Duration = Duration::from_secs(5);

pub fn create_server_info_builder<'a>(
    ping: Result<(ServerPingInfo, Duration), PingError>,
    address_string: String,
) -> (
    Option<AttachmentType<'a>>,
    Box<dyn Send + for<'b> FnOnce(&'b mut CreateEmbed) -> &'b mut CreateEmbed>,
) {
    const PACK_PNG_URL: &str = "https://packpng.com/static/pack.png";

    match ping {
        Ok(ping) => {
            let mut image = None;

            if let Some(image_url) = ping.0.favicon {
                if let Some(data) = decode_image(&image_url) {
                    image = Some(AttachmentType::Bytes {
                        data: Cow::Owned(data),
                        filename: "favicon.png".to_string(),
                    });
                }
            }

            let image_attached = image.is_some();

            (
                image,
                Box::new(move |mut embed| {
                    let pretty_name = get_pretty_name(&address_string);

                    let mut footer_text = format!("Ping: {}ms", ping.1.as_millis());

                    if pretty_name.is_some() {
                        footer_text = format!("{} • {}", address_string, footer_text);
                    }

                    embed = embed
                        .title(pretty_name.unwrap_or(&address_string))
                        .footer(|footer| footer.text(footer_text))
                        .color(Color::KERBAL)
                        .field("Status", ":green_circle: Online", true);

                    if let Some(players) = ping.0.players {
                        embed = embed.field(
                            "Players",
                            format!("{}/{}", players.online, players.max),
                            true,
                        )
                    }

                    if image_attached {
                        embed = embed.thumbnail("attachment://favicon.png");
                    }

                    if let Some(version) = ping.0.version {
                        embed = embed.field("Version", version.name, false);
                    }

                    let text = match ping.0.description.extra {
                        Some(text) => text.to_markdown(),
                        None => ping.0.description.text,
                    };
                    let text = format!("```ansi\n{}\n```", format_code_to_ansi(text));
                    embed = embed.description(text);

                    embed
                }),
            )
        }
        Err(PingError::Parse { source, .. }) => (
            None,
            Box::new(move |mut embed| {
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
                    embed = embed.field("Debug Details", format!("{source}"), false);
                }

                embed
            }),
        ),
        Err(_) => (
            None,
            Box::new(move |embed| {
                embed.title(address_string).color(Color::DARK_RED).field("Status", ":red_circle: Offline", false).field("Troubleshooting", "1. Double check the server address. Even small differences (e.g. `minecraft.net` vs `play.minecraft.net`) will cause issues.\n2. If you own this server, make sure it's online.\n3. Older versions of the game (pre-1.7) may be incompatible.\n4. If you're sure everything's correct, send doinkythederp a DM.", false).thumbnail(PACK_PNG_URL)
            }),
        ),
    }
}

pub fn parse_address(address_string: &str) -> (String, u16) {
    match split_address(address_string) {
        Some(value) => value,
        None => (address_string.to_string(), 25565),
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
