use crate::{feed_utils::FeedIdentity, AsU16, AsU64};
use ansi_term::Style;
use dashmap::DashMap;
use elytra_ping::{
    parse::{
        fancy_string::{FancyText, FancyTextComponent},
        ServerDescription,
    },
    ping_or_timeout, PingError, ServerPingInfo,
};
use hashers::fx_hash::FxHasher64;
use indoc::indoc;
use lazy_static::lazy_static;
use once_cell::sync::OnceCell;
use phf::phf_map;
use regex::{Captures, Regex};
use serenity::{
    builder::{CreateEmbed, CreateMessage},
    http::Http,
    json::hashmap_to_json_map,
    model::prelude::{
        interaction::{
            application_command::ApplicationCommandInteraction, InteractionResponseType,
        },
        AttachmentType, ChannelId, Message,
    },
    utils::Color,
};
use server_mappings::get_pretty_name;
use sqlx::{query, query_as, PgPool};
use std::{
    borrow::Cow,
    fmt::Write,
    hash::{Hash, Hasher},
    time::Duration,
};
use unindent::unindent;

pub static WEBHOOK_TOKEN_CACHE: OnceCell<DashMap<i64, String>> = OnceCell::new();

pub async fn get_webhook_token(http: impl AsRef<Http>, id: i64) -> Option<String> {
    let cache = WEBHOOK_TOKEN_CACHE.get_or_init(DashMap::new);
    match cache.get(&id) {
        Some(token) => Some(token.to_owned()),
        None => http
            .as_ref()
            .get_webhook(id.to_u64())
            .await
            .ok()
            .and_then(|webhook| webhook.token),
    }
}

#[derive(Debug)]
pub struct StandardFeed {
    pub ip: String,
    pub port: i32,
    pub channel_id: i64,
    pub guild_id: i64,
    pub last_data_hash: Option<String>,
    pub webhook_id: Option<i64>,
}

impl StandardFeed {
    pub async fn all_from_guild(db_pool: &PgPool, guild_id: i64) -> Result<Vec<Self>, sqlx::Error> {
        query_as!(
            Self,
            "select * from standard_feeds where guild_id = $1;",
            guild_id
        )
        .fetch_all(db_pool)
        .await
    }
    pub async fn all_guilds(db_pool: &PgPool) -> Result<Vec<i64>, sqlx::Error> {
        query!("select distinct (guild_id) from standard_feeds;")
            .fetch_all(db_pool)
            .await
            .map(|rows| rows.into_iter().map(|row| row.guild_id).collect())
    }
    pub async fn get(db_pool: &PgPool, identity: FeedIdentity) -> sqlx::Result<Self> {
        query_as!(
            Self,
            "select * from standard_feeds where ip = $1 and port = $2 and channel_id = $3;",
            identity.address,
            identity.port,
            identity.channel_id
        )
        .fetch_one(db_pool)
        .await
    }

    pub fn addrs(&self) -> (String, u16) {
        (self.ip.clone(), self.port.to_u16())
    }

    /// Ping the server referenced by this feed
    pub async fn ping(&self) -> Result<(ServerPingInfo, Duration), PingError> {
        ping_or_timeout(self.addrs(), PING_TIMEOUT).await
    }

    /// Check if the status of this feed has changed since the last time it was checked
    ///
    /// If it has, the new status's hash is stored in the database
    pub async fn check_hash(
        &self,
        db_pool: &PgPool,
        force_update: bool,
        status: Option<&ServerPingInfo>,
    ) -> bool {
        let mut hasher = FxHasher64::default();
        status.hash(&mut hasher);
        let hash = hasher.finish().to_string();

        if let Some(last_data_hash) = &self.last_data_hash {
            if &hash == last_data_hash {
                return force_update;
            }
        }

        let update_feed_result =
                query!("update standard_feeds set last_data_hash = $1 where ip = $2 and port = $3 and channel_id = $4;", hash, self.ip, self.port, self.channel_id)
                    .execute(db_pool)
                    .await;
        if let Err(err) = update_feed_result {
            eprint!("ERROR - failed to update the last seen data for a feed: {err}");
            sentry::with_scope(
                |scope| {
                    scope.set_extra("feed", format!("{self:?}").into());
                },
                || sentry::capture_error(&err),
            );
        }

        true
    }

    /// Ping the server referenced by this feed and send the result as a message
    ///
    /// # Arguments
    ///
    /// * `db_pool` - Used to update the last seen status for this feed
    /// * `force_update` - If enabled, skips checking if the previous status was the same before sending a new message
    ///
    /// # Returns
    ///
    /// If a message was sent (either due to the last status being different or `force_update` being enabled), returns the message.
    pub async fn run(
        &self,
        http: impl AsRef<Http>,
        db_pool: &PgPool,
        force_update: bool,
    ) -> serenity::Result<Option<Message>> {
        let ping_info = self.ping().await;

        let should_update = self
            .check_hash(
                db_pool,
                force_update,
                ping_info.as_ref().ok().map(|ping| &ping.0),
            )
            .await;

        if !should_update {
            return Ok(None);
        }

        let embed = FeedEmbed::new(self.addrs(), ping_info);

        Ok(Some(
            embed.message(http, self.channel_id.to_u64().into()).await?,
        ))
    }

    pub async fn run_webhook(
        &self,
        http: impl AsRef<Http>,
        db_pool: &PgPool,
        force_update: bool,
        webhook_id: u64,
        token: &str,
    ) -> serenity::Result<Option<Message>> {
        let ping_info = self.ping().await;

        let should_update = self
            .check_hash(
                db_pool,
                force_update,
                ping_info.as_ref().ok().map(|ping| &ping.0),
            )
            .await;

        if !should_update {
            return Ok(None);
        }

        let embed = FeedEmbed::new(self.addrs(), ping_info);

        let message = embed.webhook(http, webhook_id, token).await?;
        Ok(Some(message))
    }
}

impl From<EditFeed> for StandardFeed {
    fn from(value: EditFeed) -> Self {
        Self {
            channel_id: value.channel_id,
            guild_id: value.guild_id,
            ip: value.ip,
            last_data_hash: None,
            port: value.port,
            webhook_id: value.webhook_id,
        }
    }
}

#[derive(Debug)]
pub struct EditFeed {
    pub ip: String,
    pub port: i32,
    pub channel_id: i64,
    pub guild_id: i64,
    pub message_id: Option<i64>,
    pub webhook_id: Option<i64>,
}

impl EditFeed {
    pub async fn all_from_guild(
        db_pool: &PgPool,
        guild_id: i64,
    ) -> Result<Vec<EditFeed>, sqlx::Error> {
        query_as!(
            Self,
            "select * from edit_feeds where guild_id = $1;",
            guild_id
        )
        .fetch_all(db_pool)
        .await
    }
    pub async fn all_guilds(db_pool: &PgPool) -> Result<Vec<i64>, sqlx::Error> {
        query!("select distinct (guild_id) from edit_feeds;")
            .fetch_all(db_pool)
            .await
            .map(|rows| rows.into_iter().map(|row| row.guild_id).collect())
    }
    pub async fn get(db_pool: &PgPool, identity: FeedIdentity) -> sqlx::Result<Self> {
        query_as!(
            Self,
            "select * from edit_feeds where ip = $1 and port = $2 and channel_id = $3;",
            identity.address,
            identity.port,
            identity.channel_id
        )
        .fetch_one(db_pool)
        .await
    }
}

type EmbedTransformer = Box<dyn Send + FnOnce(&mut CreateEmbed) -> &mut CreateEmbed>;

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
                        status: ":green_circle: Online",
                        color: Color::KERBAL,
                    }
                    .apply(embed);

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
                    let text = format!("```ansi\n{description}\n```");
                    embed.description(text)
                })
            }
            Err(PingError::Parse { source, .. }) => Box::new(move |mut embed| {
                BaseFeedEmbed {
                    address_string: &address_string,
                    latency: None,
                    status: ":green_circle: Online",
                    color: Color::GOLD,
                }
                .apply(embed);

                embed = embed
                    .color(Color::GOLD)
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
            Err(_) => Box::new(move |embed| {
                BaseFeedEmbed {
                    address_string: &address_string,
                    latency: None,
                    status: ":red_circle: Offline",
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
    pub async fn webhook(
        self,
        http: impl AsRef<Http>,
        webhook_id: u64,
        token: &str,
    ) -> serenity::Result<Message> {
        send_webhook(http, webhook_id, token, |mut message| {
            if let Some(image) = self.attachment {
                message = message.add_file(image);
            }

            message.embed(self.create_embed)
        })
        .await
    }
}

struct BaseFeedEmbed<'a> {
    address_string: &'a str,
    latency: Option<Duration>,
    status: &'a str,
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
            .title(pretty_name.unwrap_or(self.address_string))
            .field("Status", self.status, true)
            .color(self.color);
    }
}

fn parse_favicon<'a>(favicon: String) -> Option<AttachmentType<'a>> {
    const IMAGE_BASE: &str = "data:image/png;base64,";
    let image_url = favicon.strip_prefix(IMAGE_BASE)?;
    let data = base64::decode(image_url).ok()?;
    Some(AttachmentType::Bytes {
        data: Cow::Owned(data),
        filename: "favicon.png".to_string(),
    })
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

                    text
                }
            })
            .collect()
    }

    fn format_legacy_text(text: String) -> String {
        lazy_static! {
            static ref COLOR_PATTERN: Regex = Regex::new("(?i)§([0-9a-fk-or])").unwrap();
        }

        static ANSI_CODES: phf::Map<&str, &str> = phf_map! {
            "0" => "30",
            "1" => "34",
            "2" => "32",
            "3" => "36",
            "4" => "31",
            "5" => "35",
            "6" => "33",
            "7" => "37",
            "8" => "90",
            "9" => "94",
            "a" => "92",
            "b" => "96",
            "c" => "91",
            "d" => "95",
            "e" => "93",
            "f" => "97",
            "k" => "0",
            "l" => "1",
            "m" => "9",
            "n" => "4",
            "o" => "3",
            "r" => "0",
        };

        let text = COLOR_PATTERN
            .replace_all(&text, |captures: &Captures| {
                let code = captures.get(1).unwrap().as_str();
                let color = ANSI_CODES.get(code).unwrap_or(&"0");

                format!("\x1B[0m\x1B[0;{color}m")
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
