use ansi_term::Style;
use async_trait::async_trait;
use craftserver::{CommandOptions, Named, INVALID_REQUEST};
use elytra_ping::parse::fancy_string::{FancyText, FancyTextComponent};
use elytra_ping::parse::ServerDescription;
use elytra_ping::{ping_or_timeout, PingError, ServerPingInfo};
use lazy_static::lazy_static;
use regex::{Captures, Regex, RegexBuilder};
use serenity::builder::CreateEmbed;
use serenity::model::prelude::command::CommandOptionType;
use serenity::model::prelude::interaction::application_command::ApplicationCommandInteraction;
use serenity::model::prelude::interaction::InteractionResponseType;
use serenity::prelude::Context;
use serenity::utils::Color;
use serenity::{builder::CreateApplicationCommand, model::prelude::AttachmentType};
use server_mappings::get_pretty_name;
use std::borrow::Cow;
use unindent::unindent;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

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

                    let description = unindent(&format_server_description(ping.0.description));
                    let text = format!("```ansi\n{}\n```", description);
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

fn format_server_description(description: ServerDescription) -> String {
    fn format_fancy_text(text: FancyText) -> String {
        text.0
            .into_iter()
            .map(|component| match component {
                FancyTextComponent::PlainText { text } => text.trim().to_string(),
                FancyTextComponent::ColorText { color, text } => {
                    lazy_static! {
                        static ref RGB_PATTERN: Regex =
                            Regex::new("(?i)^#([a-f0-9]{2})([a-f0-9]{2})([a-f0-9]{2})$").unwrap();
                    }

                    if let Some(_captures) = RGB_PATTERN.find(&color) {
                        // discord's ansi rgb support is non-existent :|

                        // let red = captures.get(1).unwrap().as_str();
                        // let red = u8::from_str_radix(red, 16).unwrap();

                        // let green = captures.get(2).unwrap().as_str();
                        // let green = u8::from_str_radix(green, 16).unwrap();

                        // let blue = captures.get(3).unwrap().as_str();
                        // let blue = u8::from_str_radix(blue, 16).unwrap();

                        // return Style::new().fg(RGB(red, green, blue)).paint(text).to_string();
                        return text;
                    }

                    let color = match color.as_ref() {
                        // dark colors
                        "black" => "30",
                        "dark_red" => "31",
                        "dark_green" => "32",
                        "gold" => "33",
                        "dark_blue" => "34",
                        "dark_purple" => "35",
                        "dark_aqua" => "36",
                        "gray" => "37",
                        // bright colors
                        "dark_gray" => "90",
                        "red" => "91",
                        "green" => "92",
                        "yellow" => "93",
                        "blue" => "94",
                        "light_purple" => "95",
                        "aqua" => "96",
                        "white" => "97",
                        // other
                        _ => "0",
                    };

                    format!("\x1B[0m\x1B[0;{}m{}\x1B[0m", color, text.trim())
                }
                FancyTextComponent::NestedText {
                    bold,
                    italic,
                    underlined,
                    strikethrough,
                    obfuscated,
                    extra,
                } => {
                    let mut text = format_fancy_text(extra);

                    if obfuscated {
                        text = text.chars().map(|_| '█').collect();
                    }

                    if strikethrough {
                        text = Style::new().strikethrough().paint(text).to_string();
                    }

                    if underlined {
                        text = Style::new().underline().paint(text).to_string();
                    }

                    if italic {
                        text = Style::new().italic().paint(text).to_string();
                    }

                    if bold {
                        text = Style::new().bold().paint(text).to_string();
                    }

                    text.trim().to_string()
                }
            })
            .collect()
    }

    fn format_legacy_text(text: String) -> String {
        lazy_static! {
            static ref COLOR_PATTERN: Regex = Regex::new("(?i)§([0-9a-fk-or])").unwrap();
        }

        let colors = HashMap::from([
            ("0", "30"),
            ("1", "34"),
            ("2", "32"),
            ("3", "36"),
            ("4", "31"),
            ("5", "35"),
            ("6", "33"),
            ("7", "37"),
            ("8", "90"),
            ("9", "94"),
            ("a", "92"),
            ("b", "96"),
            ("c", "91"),
            ("d", "95"),
            ("e", "93"),
            ("f", "97"),
            ("k", ""),
            ("l", "1"),
            ("m", "9"),
            ("n", "4"),
            ("o", "3"),
            ("r", "0"),
        ]);

        let text = COLOR_PATTERN
            .replace_all(&text, |captures: &Captures| {
                let code = captures.get(1).unwrap().as_str();
                let color = colors.get(code).unwrap_or(&"0");

                format!("\x1B[0m\x1B[0;{}m", color)
            })
            .trim()
            .to_string();

        text
    }

    let text = match description.extra {
        Some(text) => format_fancy_text(text),
        None => description.text,
    };

    format_legacy_text(text)
}
