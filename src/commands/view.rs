use std::borrow::Cow;
use std::time::Duration;

use async_trait::async_trait;
use craftserver::{CommandOptions, INVALID_REQUEST};
use minecraft_slp::ping_or_timeout;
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

                        embed
                    })
                }))
            }
            Err(_) => CommandResponse::Message(Box::new(|message| {
                const PACK_PNG_URL: &str = "https://packpng.com/static/pack.png";
                message.embed(|embed| embed.title(address_string).color(Color::DARK_RED).field("Status", ":red_circle: Offline", false).field("Troubleshooting", "1. Check if the server is online.\n2. Older versions of the game may be incompatible.\n3. If you're sure everything's correct, send doinkythederp a DM.", false).thumbnail(PACK_PNG_URL))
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
