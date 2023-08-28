use std::pin::Pin;

use async_trait::async_trait;
use craftserver_utils::AsU16;
use futures::{stream::BoxStream, Stream};

use crate::IdModel;

pub mod edit;
pub mod generic;
pub mod standard;

/// Provides an interface for accessing information
/// that is available from every type of feed.
#[async_trait]
pub trait FeedInfo: Send + Sync {
    fn id(&self) -> i32;
    fn channel_id(&self) -> i64;
    fn guild_id(&self) -> i64;
    fn host(&self) -> &str;
    fn port(&self) -> i32;
    fn webhook_id(&self) -> Option<i64>;
    fn address_string(&self) -> String {
        format!("{}:{}", self.host(), self.port())
    }

    fn address(&self) -> (String, u16) {
        (self.host().to_owned(), self.port().to_u16())
    }
}

pub trait AddressPortModel: IdModel {
    fn all_addresses_and_ports(
        db_pool: &Self::DbPool,
    ) -> BoxStream<'_, sqlx::Result<(String, u16)>>;
    fn all_with_address(
        address: (String, u16),
        db_pool: &Self::DbPool,
    ) -> BoxStream<'_, sqlx::Result<Self>>
    where
        Self: Sized;
}

/*



type EmbedTransformer = Box<dyn Send + FnOnce(&mut CreateEmbed) -> &mut CreateEmbed>;

/// Represents all of the info required to create a feed embed.
/// Use one of the various methods to send it in a certain context.
pub struct FeedEmbed<'a> {
    pub create_embed: EmbedTransformer,
    pub attachment: Option<AttachmentType<'a>>,
}

const PACK_PNG_URL: &str = "https://packpng.com/static/pack.png";
pub const PING_TIMEOUT: Duration = Duration::from_secs(5);

impl<'a> FeedEmbed<'a> {
    pub fn new(
        server: (String, u16),
        response: Result<(ServerPingInfo, Duration), PingError>,
    ) -> Self {
        let address_string = {
            let mut ip = server.0;
            if server.1 != 25565 {
                write!(ip, ":{}", server.1).unwrap();
            }
            ip
        };

        let mut attachment = None;

        let create_embed: EmbedTransformer = match response {
            Ok(ping) => {
                attachment = ping.0.favicon.and_then(parse_favicon);
                let image_attached = attachment.is_some();

                Box::new(move |mut embed| {
                    BaseFeedEmbed {
                        address_string: &address_string,
                        latency: Some(ping.1),
                        emoji: GREEN_CIRCLE,
                        color: Color::KERBAL,
                    }
                    .apply(embed);

                    if let Some(players) = ping.0.players {
                        let fraction = format!("{}/{}", players.online, players.max);
                        let mut use_short_format = true;

                        // short players format is used if there are no players in the sample
                        if let Some(sample) = players.sample {
                            let sample_size = sample.len();
                            if !sample.is_empty() {
                                use_short_format = false;
                                let raw_block = sample
                                    .into_iter()
                                    .filter_map(|player| player.name)
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                let mut rendered =
                                    unindent(&format_legacy_text(raw_block)).escape_codeblock();

                                // make it clear to the user that these are not the only players online
                                if sample_size < players.online as usize {
                                    let remaining = players.online as usize - sample_size;
                                    write!(rendered, "\n\x1b[0m... and {remaining} more ...",)
                                        .unwrap();
                                }

                                embed = embed.field(
                                    format!("Players - {fraction}"),
                                    MessageBuilder::new().push_codeblock(rendered, Some("ansi")),
                                    false,
                                );
                            }
                        }

                        if use_short_format {
                            embed = embed.field(
                                "Players",
                                format!("{}/{}", players.online, players.max),
                                true,
                            );
                        }
                    }

                    if image_attached {
                        embed = embed.thumbnail("attachment://favicon.png");
                    }

                    if let Some(version) = ping.0.version {
                        embed = embed.field("Version", version.name.escape_md(), false);
                    }

                    let rendered_description =
                        unindent(&format_server_description(ping.0.description)).escape_codeblock();
                    embed.description(
                        MessageBuilder::new().push_codeblock(rendered_description, Some("ansi")),
                    )
                })
            }
            Err(PingError::Parse { source, .. }) => Box::new(move |mut embed| {
                BaseFeedEmbed {
                    address_string: &address_string,
                    latency: None,
                    emoji: GREEN_CIRCLE,
                    color: Color::GOLD,
                }
                .apply(embed);

                embed = embed
                    .color(Color::GOLD)
                    .field(
                        "Note",
                        "The server appears to be online, but is incompatible with CraftServer.",
                        false,
                    )
                    .thumbnail(PACK_PNG_URL);

                if std::env::var("DEBUG").is_ok() {
                    embed = embed.field("Debug Details", format!("{source}"), false);
                }

                embed
            }),
            Err(_) => Box::new(move |embed| {
                BaseFeedEmbed {
                    address_string: &address_string,
                    latency: None,
                    emoji: RED_CIRCLE,
                    color: Color::DARK_RED,
                }
                .apply(embed);

                const TROUBLESHOOT_MSG: &str = indoc! {"
                    1. Double check the server address. Even small differences (e.g. `minecraft.net` vs `mynecraft.net`) will cause issues.
                    2. If you own this server, make sure it's online.
                    3. Older versions of the game (pre-1.7) may be incompatible.
                    4. If you're sure everything's correct, ask for help in the support server.
                "};

                embed
                    .field("Troubleshooting", TROUBLESHOOT_MSG, false)
                    .thumbnail(PACK_PNG_URL)
            }),
        };

        Self {
            create_embed,
            attachment,
        }
    }

    /// Ping the provided server info, then create an embed with its information
    pub async fn via_ping(server: (String, u16)) -> FeedEmbed<'a> {
        let ping = ping_or_timeout(server.clone(), PING_TIMEOUT).await;
        Self::new(server, ping)
    }

    /// Parse and ping the provided server info, then create an embed with its information
    pub async fn via_ping_str(server: &str) -> FeedEmbed<'a> {
        let server = parse_address(server);
        Self::via_ping(server).await
    }

    /// Respond to an interaction with this embed
    pub async fn interaction(
        self,
        http: impl AsRef<Http>,
        interaction: &ApplicationCommandInteraction,
    ) -> serenity::Result<()> {
        interaction
            .create_interaction_response(http, |response| {
                response
                    .kind(InteractionResponseType::ChannelMessageWithSource)
                    .interaction_response_data(|message| {
                        if let Some(image) = self.attachment {
                            message.add_file(image);
                        }

                        message.embed(self.create_embed)
                    })
            })
            .await
    }

    /// Followup to an interaction with this embed
    pub async fn followup_interaction(
        self,
        http: impl AsRef<Http>,
        interaction: &ApplicationCommandInteraction,
    ) -> serenity::Result<Message> {
        interaction
            .create_followup_message(http, |message| {
                if let Some(image) = self.attachment {
                    message.add_file(image);
                }

                message.embed(self.create_embed)
            })
            .await
    }

    /// Send a message in a channel with this embed
    pub async fn message(
        self,
        http: impl AsRef<Http>,
        channel_id: ChannelId,
    ) -> serenity::Result<Message> {
        channel_id
            .send_message(http, |mut message| {
                if let Some(image) = self.attachment {
                    message = message.add_file(image);
                }

                message.embed(self.create_embed)
            })
            .await
    }

    /// Send a webhook with this embed
    ///
    /// If `token` is `None`, it will be retrieved from the cache or fetched.
    pub async fn webhook(
        self,
        http: impl AsRef<Http>,
        webhook_id: u64,
        token: Option<String>,
    ) -> serenity::Result<Message> {
        let token = infer_webhook_token(&http, webhook_id, token).await?;

        send_webhook(http, webhook_id, &token, |mut message| {
            if let Some(image) = self.attachment {
                message = message.add_file(image);
            }

            message.embed(self.create_embed)
        })
        .await
    }

    pub async fn message_edit(
        self,
        http: impl AsRef<Http>,
        channel_id: ChannelId,
        message_id: u64,
    ) -> serenity::Result<Message> {
        channel_id
            .edit_message(http, message_id, |mut message| {
                if let Some(image) = self.attachment {
                    message.0.remove("attachments");
                    message = message.attachment(image);
                }
                message.embed(self.create_embed)
            })
            .await
    }

    pub async fn webhook_edit(
        self,
        http: impl AsRef<Http>,
        webhook_id: u64,
        message_id: u64,
        token: Option<String>,
    ) -> serenity::Result<()> {
        let token = infer_webhook_token(&http, webhook_id, token).await?;

        edit_webhook(http, webhook_id, &token, message_id, |mut message| {
            if let Some(image) = self.attachment {
                message.0.remove("attachments");
                message = message.attachment(image);
            }
            message.embed(self.create_embed)
        })
        .await
    }
}

struct BaseFeedEmbed<'a> {
    address_string: &'a str,
    latency: Option<Duration>,
    emoji: &'a str,
    color: Color,
}

impl<'a> BaseFeedEmbed<'a> {
    fn apply(self, embed: &mut CreateEmbed) {
        let mut footer_components = Vec::new();

        let pretty_name = get_pretty_name(self.address_string);
        if pretty_name.is_some() {
            footer_components.push(self.address_string);
        }

        let latency = self
            .latency
            .map(|latency| format!("Ping: {}ms", latency.as_millis()));
        if let Some(latency) = &latency {
            footer_components.push(latency);
        }

        let footer_text = footer_components.join(" • ");
        if !footer_text.is_empty() {
            embed.footer(|footer| footer.text(footer_text));
        }

        embed
            .title(
                MessageBuilder::new()
                    .push(format!("{} — ", self.emoji))
                    .push_safe(pretty_name.unwrap_or(self.address_string)),
            )
            .color(self.color);
    }
}

fn parse_favicon<'a>(favicon: String) -> Option<AttachmentType<'a>> {
    const IMAGE_BASE: &str = "data:image/png;base64,";
    let image_url = favicon.strip_prefix(IMAGE_BASE)?;
    let data = BASE64.decode(image_url).ok()?;
    Some(AttachmentType::Bytes {
        data: Cow::Owned(data),
        filename: "favicon.png".to_string(),
    })
}

fn format_legacy_text(text: String) -> String {
    lazy_static! {
        static ref COLOR_PATTERN: Regex = Regex::new("(?i)§([0-9a-fk-or])").unwrap();
    }

    static ANSI_CODES: phf::Map<&str, &[&str]> = phf_map! {
        "0" => &["0", "30"],
        "1" => &["0", "34"],
        "2" => &["0", "32"],
        "3" => &["0", "36"],
        "4" => &["0", "31"],
        "5" => &["0", "35"],
        "6" => &["0", "33"],
        "7" => &["0", "37"],
        "8" => &["1", "30"],
        "9" => &["1", "34"],
        "a" => &["1", "32"],
        "b" => &["1", "36"],
        "c" => &["1", "31"],
        "d" => &["1", "35"],
        "e" => &["1", "33"],
        "f" => &["1", "37"],
        "k" => &[],
        "l" => &["1"],
        "m" => &["9"],
        "n" => &["4"],
        "o" => &["3"],
        "r" => &["0"],
    };

    let text = COLOR_PATTERN
        .replace_all(&text, |captures: &Captures| {
            let code = captures.get(1).unwrap().as_str();
            if let Some(colors) = ANSI_CODES.get(code) {
                colors
                    .iter()
                    .map(|color| format!("\x1b[{}m", color))
                    .collect()
            } else {
                String::default()
            }
        })
        .trim()
        .to_string();

    text
}

fn format_server_description(description: ServerDescription) -> String {
    fn format_fancy_text(text: FancyText) -> String {
        text.0
            .into_iter()
            .map(|component| match component {
                FancyTextComponent::PlainText { text } => text,
                FancyTextComponent::ColorText { text, .. } => text,
                FancyTextComponent::NestedText {
                    bold,
                    italic,
                    underlined,
                    strikethrough,
                    obfuscated: _,
                    extra,
                } => {
                    let mut text = format_fancy_text(extra);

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

                    text
                }
            })
            .collect()
    }

    let text = match description.extra {
        Some(text) => format_fancy_text(text),
        None => description.text,
    };

    format_legacy_text(text)
}

fn split_address(full_address: &str) -> Option<(String, u16)> {
    let mut address_parts = full_address.rsplit(':');
    let port = address_parts.next()?.parse().ok()?;
    let address = address_parts.rev().collect::<String>();
    Some((address, port))
}

pub fn parse_address(address_string: &str) -> (String, u16) {
    match split_address(address_string) {
        Some(value) => value,
        None => (address_string.to_string(), 25565),
    }
}

pub async fn send_webhook<'a, F>(
    http: impl AsRef<Http>,
    webhook_id: u64,
    token: &str,
    f: F,
) -> serenity::Result<Message>
where
    for<'b> F: FnOnce(&'b mut CreateMessage<'a>) -> &'b mut CreateMessage<'a>,
{
    let mut msg = CreateMessage::default();
    f(&mut msg);
    let map = hashmap_to_json_map(msg.0);

    let message = if msg.2.is_empty() {
        http.as_ref()
            .execute_webhook(webhook_id, token, true, &map)
            .await?
    } else {
        http.as_ref()
            .execute_webhook_with_files(webhook_id, token, true, msg.2, &map)
            .await?
    }
    .unwrap();

    Ok(message)
}

async fn edit_webhook<'a, F>(
    http: impl AsRef<Http>,
    webhook_id: u64,
    token: &str,
    message_id: u64,
    f: F,
) -> serenity::Result<()>
where
    for<'b> F: FnOnce(&'b mut EditMessage<'a>) -> &'b mut EditMessage<'a>,
{
    let mut msg = EditMessage::default();
    f(&mut msg);
    let map = hashmap_to_json_map(msg.0);

    if msg.1.is_empty() {
        http.as_ref()
            .edit_webhook_message(webhook_id, token, message_id, &map)
            .await?;
    } else {
        let mut request = RequestBuilder::new(RouteInfo::EditWebhookMessage {
            token,
            webhook_id,
            message_id,
        });
        request.multipart(Some(Multipart {
            files: msg.1.into_iter().map(Into::into).collect(),
            payload_json: Some(to_value(map)?),
            fields: vec![],
        }));
        http.as_ref().fire::<Message>(request.build()).await?;
    };

    Ok(())
}

async fn infer_webhook_token(
    http: impl AsRef<Http>,
    webhook_id: u64,
    token: Option<String>,
) -> serenity::Result<String> {
    if let Some(token) = token {
        return Ok(token);
    }
    // might be good to not use serenity's error enum here
    get_webhook_token(&http, webhook_id.to_i64())
        .await
        .ok_or(serenity::Error::Other(
            "I don't have permission to manage webhooks in the status feed's channel.",
        ))
}
*/
