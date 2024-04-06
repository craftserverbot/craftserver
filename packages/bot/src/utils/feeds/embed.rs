use std::{
    borrow::Cow,
    fmt::{Debug, Display, Write},
    hash::{Hash, Hasher},
    sync::{Arc, RwLock},
    time::Duration,
};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use const_format::concatcp;
use craftserver_card::pick_theme_color;
use craftserver_models::{
    feeds::FeedInfo,
    history::{HistoricalData, ServerPing},
};
use craftserver_utils::AsI64;
use elytra_ping::{
    bedrock::{BedrockPingError, BedrockServerInfo},
    parse::FancyText,
    ping_or_timeout,
    protocol::ProtocolError,
    JavaServerInfo, PingError,
};
use indoc::indoc;
use lazy_static::lazy_static;
use nu_ansi_term::{Rgb, Style};
use phf::phf_map;
use regex::{Captures, Regex};
use serde_json::to_value;
use serenity::{
    builder::{
        CreateEmbed, CreateInteractionResponseData, CreateInteractionResponseFollowup,
        CreateMessage, EditInteractionResponse, EditMessage,
    },
    http::{multipart::Multipart, request::RequestBuilder, routing::RouteInfo, CacheHttp, Http},
    json::hashmap_to_json_map,
    model::{
        prelude::{
            interaction::{
                application_command::ApplicationCommandInteraction, InteractionResponseType,
            },
            message_component::MessageComponentInteraction,
            AttachmentType, ChannelId, Message,
        },
        Timestamp,
    },
    utils::{Color, MessageBuilder},
};
use server_mappings::get_pretty_name;
use sqlx::PgPool;
use unindent::unindent;

use super::{BEDROCK_PORT, BEDROCK_RETRIES, BEDROCK_RETRY_TIMEOUT, JAVA_PORT, PING_TIMEOUT};
use crate::utils::{get_webhook_token, string::EscapeMarkdown, AttachmentTypeExt};

#[derive(Debug, Clone)]
pub enum PingResults {
    Ok {
        server_info: JavaServerInfo,
        latency: Duration,
        rendered_description: String,
    },
    ParseErr(Option<String>),
    Err,
}

// this hash impl is used by standard feeds to determine if
// it's neccesary to send a new message after pinging a server
impl Hash for PingResults {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            PingResults::Ok { server_info, .. } => {
                state.write_u8(0);
                server_info.hash(state);
                // we don't hash the latency or generated content since it's not
                // worth invalidating the old message over
            }
            PingResults::ParseErr(source) => {
                state.write_u8(1);
                source.hash(state);
            }
            PingResults::Err => {
                state.write_u8(2);
            }
        }
    }
}

impl From<(JavaServerInfo, Duration)> for PingResults {
    fn from((server_info, latency): (JavaServerInfo, Duration)) -> Self {
        PingResults::Ok {
            rendered_description: unindent(&format_ansi_code_block(
                server_info.description.clone().into(),
            ))
            .escape_codeblock(),
            server_info,
            latency,
        }
    }
}

/// Represents all of the info required to create a feed embed.
/// Use one of the various methods to send it in a certain context.
#[derive(Debug, Clone)]
pub struct FeedEmbed {
    results: PingResults,
    address: (String, u16),
    attachments: Arc<RwLock<Vec<AttachmentType<'static>>>>,
    bedrock: bool,
    server_history: Option<HistoricalData>,
}

pub const PACK_PNG_URL: &str = "https://packpng.com/static/pack.png";
pub const THUMBNAIL_FILENAME: &str = "favicon.png";
pub const THUMBNAIL_URL: &str = concatcp!("attachment://", THUMBNAIL_FILENAME);
pub const CARD_FILENAME: &str = "card.png";
pub const CARD_URL: &str = concatcp!("attachment://", CARD_FILENAME);

impl FeedEmbed {
    pub fn new(
        address: (String, u16),
        response: Result<(JavaServerInfo, Duration), PingError>,
    ) -> Self {
        let mut attachments = vec![];
        let results = match response {
            Ok(ping_results) => {
                if let Some(favicon) = ping_results.0.favicon.clone().and_then(parse_favicon) {
                    attachments.push(favicon);
                }
                ping_results.into()
            }
            Err(PingError::Protocol {
                source: ProtocolError::JsonParse { source, .. },
                ..
            }) => PingResults::ParseErr(std::env::var("DEBUG").is_ok().then(|| source.to_string())),
            Err(_) => PingResults::Err,
        };
        Self {
            address,
            attachments: Arc::new(RwLock::new(attachments)),
            results,
            bedrock: false,
            server_history: None,
        }
    }

    pub fn new_bedrock(
        address: (String, u16),
        response: Result<(BedrockServerInfo, Duration), BedrockPingError>,
    ) -> Self {
        Self {
            address,
            attachments: Arc::default(),
            results: match response {
                Ok((server_info, latency)) => {
                    let mut server_info = JavaServerInfo::from(server_info);
                    // TODO: iterate over description elements
                    // ping.description.text = ping
                    //     .description
                    //     .text
                    //     .map(|t| bedrock_emoji_map::replace_emojis(&t));
                    PingResults::from((server_info, latency))
                }
                Err(BedrockPingError::ServerInfoParse { .. }) => PingResults::ParseErr(None),
                Err(_) => PingResults::Err,
            },
            bedrock: true,
            server_history: None,
        }
    }

    fn create_embeds(&self) -> Vec<CreateEmbed> {
        let mut primary_embed = CreateEmbed::default();

        primary_embed.timestamp(Timestamp::now());

        let default_address = if self.bedrock {
            BEDROCK_PORT
        } else {
            JAVA_PORT
        };

        let address_string = {
            let mut ip = self.address.0.clone();
            if self.address.1 != default_address {
                write!(ip, ":{}", self.address.1).unwrap();
            }
            ip
        };

        let mut footer_components = Vec::new();

        let pretty_name = get_pretty_name(&self.address.0);
        if pretty_name.is_some() {
            footer_components.push(&*address_string);
        }

        let latency_ms: Option<String> = match &self.results {
            PingResults::Ok { latency, .. } => Some(format!("Latency: {}ms", latency.as_millis())),
            _ => None,
        };
        if let Some(latency) = &latency_ms {
            footer_components.push(latency);
        }

        let footer_text = footer_components.join("\u{2004}•\u{2004}");
        if !footer_text.is_empty() {
            primary_embed.footer(|footer| footer.text(footer_text));
        }

        let server_name = pretty_name.unwrap_or(&address_string);
        primary_embed.title(server_name);

        match &self.results {
            PingResults::Ok {
                server_info,
                rendered_description,
                ..
            } => {
                primary_embed.color(Color::KERBAL);

                if let Some(players) = &server_info.players {
                    let fraction = PlayerCount(players.online, players.max).to_string();
                    let mut use_short_format = true;

                    // short players format is used if there are no players in the sample
                    if let Some(sample) = &players.sample {
                        let sample_size = sample.len();
                        if !sample.is_empty() {
                            use_short_format = false;
                            let raw_block = sample
                                .iter()
                                .filter_map(|player| player.name.as_deref())
                                .collect::<Vec<_>>()
                                .join("\n");
                            let mut rendered =
                                unindent(&format_legacy_text(raw_block)).escape_codeblock();

                            // make it clear to the user that these are not the only players online
                            if sample_size < players.online as usize {
                                let remaining = players.online as usize - sample_size;
                                write!(rendered, "\n\x1b[0m… and {remaining} more …",).unwrap();
                            }

                            primary_embed.field(
                                format!("Players - {fraction}"),
                                MessageBuilder::new().push_codeblock(rendered, Some("ansi")),
                                false,
                            );
                        }
                    }

                    if use_short_format {
                        primary_embed.field(
                            "Players",
                            PlayerCount(players.online, players.max).to_string(),
                            true,
                        );
                    }
                }

                if self
                    .attachments
                    .read()
                    .unwrap()
                    .iter()
                    .any(|a| a.filename() == Some(THUMBNAIL_FILENAME))
                {
                    primary_embed.thumbnail(THUMBNAIL_URL);
                }

                if let Some(version) = &server_info.version {
                    primary_embed.field("Version", version.name.escape_md(), false);
                }
                primary_embed.description(
                    MessageBuilder::new().push_codeblock(rendered_description, Some("ansi")),
                );
            }
            PingResults::ParseErr(source) => {
                primary_embed.color(Color::GOLD);
                primary_embed.field(
                    "Note",
                    "The server appears to be online, but is incompatible with CraftServer. Please use the `/bot-info` command to join the support server and report this issue.",
                    false,
                );
                primary_embed.thumbnail(PACK_PNG_URL);

                if let Some(source) = source {
                    primary_embed.field("Debug Details", source, false);
                }
            }
            PingResults::Err => {
                primary_embed.color(Color::DARK_RED);
                primary_embed.field(
                    "Troubleshooting",
                    indoc! {"
                        1. Double check the server address. Even small differences (e.g. `minecraft.net` vs `mynecraft.net`) will cause issues.
                        2. If you own this server, make sure it's online.
                        3. Older versions of the game (pre-1.7) may be incompatible.
                        4. If you're sure everything's correct, ask for help in the support server (/bot-info).
                    "},
                    false,
                );
                primary_embed.thumbnail(PACK_PNG_URL);
            }
        }

        let mut embeds = vec![primary_embed];

        if let Some(history) = &self.server_history {
            embeds.push(Self::create_history_embed(
                server_name,
                history,
                &self.attachments,
            ));
        }

        embeds
    }

    fn create_history_embed(
        server_name: &str,
        history: &HistoricalData,
        attachments: &RwLock<Vec<AttachmentType<'static>>>,
    ) -> CreateEmbed {
        let mut embed = CreateEmbed::default();
        embed.description("**Statistics**").color(Color::KERBAL);
        let uptime = (history.uptime_percent() * 100.0).round();
        let player_history = history.pings.iter().map(|p| p.players);
        let avg_players = player_history.clone().sum::<u32>() / history.samples() as u32;
        embed.field("Uptime", format!("{uptime}%"), true).field(
            "Average Players",
            PlayerCount::format_number(avg_players),
            true,
        );
        let theme_color = pick_theme_color(history);
        let theme_color_rgb = theme_color.to_rgb();
        embed.color(Color::from_rgb(
            theme_color_rgb.r,
            theme_color_rgb.g,
            theme_color_rgb.b,
        ));
        let mut attachments = attachments.write().unwrap();
        if attachments
            .iter()
            .any(|a| a.filename() == Some(CARD_FILENAME))
        {
            eprintln!("Card creation already finished");
            embed.attachment(CARD_FILENAME);
        } else {
            match craftserver_card::create_card(server_name, history, &theme_color) {
                Ok(image) => {
                    eprintln!("Card creation success");
                    let attachment = AttachmentType::Bytes {
                        data: Cow::Owned(image.as_bytes().to_owned()),
                        filename: CARD_FILENAME.to_string(),
                    };
                    attachments.push(attachment);
                    embed.attachment(CARD_FILENAME);
                }
                Err(err) => eprintln!("Card creation failed: {err}"),
            }
        }
        embed
    }

    /// Ping the provided Java server, then create an embed with its information
    pub async fn new_from_address(server: (String, u16), bedrock: bool, db_pool: &PgPool) -> Self {
        let embed = if bedrock {
            let ping =
                elytra_ping::bedrock::ping(server.clone(), BEDROCK_RETRY_TIMEOUT, BEDROCK_RETRIES)
                    .await;
            Self::new_bedrock(server, ping)
        } else {
            let ping = ping_or_timeout(server.clone(), PING_TIMEOUT).await;
            Self::new(server, ping)
        };
        embed.log_ping(db_pool).await.unwrap();
        embed
    }

    /// Parse and ping the provided server info, then create an embed with its information
    pub async fn new_from_address_str(
        server: &str,
        bedrock: Option<bool>,
        db_pool: &PgPool,
    ) -> Self {
        if let Some(bedrock) = bedrock {
            let address = parse_address(server, bedrock);
            Self::new_from_address(address, bedrock, db_pool).await
        } else {
            let ping = |bedrock: bool| {
                let address = parse_address(server, bedrock);
                let db_pool = db_pool.clone();
                async move { Self::new_from_address(address, bedrock, &db_pool).await }
            };
            let bedrock = tokio::spawn(ping(true));
            let java = ping(false).await;
            if java.is_online() {
                bedrock.abort();
                java
            } else {
                let bedrock = bedrock.await.unwrap();
                if bedrock.is_online() {
                    bedrock
                } else {
                    java
                }
            }
        }
    }

    /// Ping the provided feed, then create an embed with its information
    pub async fn new_from_feed(feed: &impl FeedInfo, db_pool: &PgPool) -> Self {
        let mut embed = Self::new_from_address(feed.address(), feed.is_bedrock(), db_pool).await;
        embed.add_statistics(db_pool).await.unwrap();
        embed
    }

    /// Respond to an interaction with this embed
    pub async fn interaction<'a>(
        &self,
        http: impl AsRef<Http>,
        interaction: &ApplicationCommandInteraction,
        extra: impl for<'b> FnOnce(&'b mut CreateInteractionResponseData<'a>),
    ) -> serenity::Result<()> {
        interaction
            .create_interaction_response(http, |response| {
                response
                    .kind(InteractionResponseType::ChannelMessageWithSource)
                    .interaction_response_data(move |message| {
                        for image in &*self.attachments.read().unwrap() {
                            message.add_file(image.clone());
                        }

                        message.add_embeds(self.create_embeds());
                        extra(message);
                        message
                    })
            })
            .await
    }

    /// Followup to an interaction with this embed
    pub async fn followup_interaction<'a>(
        &self,
        http: impl AsRef<Http>,
        interaction: &ApplicationCommandInteraction,
        extra: impl for<'b> FnOnce(&'b mut CreateInteractionResponseFollowup<'a>),
    ) -> serenity::Result<Message> {
        interaction
            .create_followup_message(http, |message| {
                message.add_embeds(self.create_embeds());
                for image in &*self.attachments.read().unwrap() {
                    message.add_file(image.clone());
                }

                extra(message);
                message
            })
            .await
    }

    /// Followup to an interaction with this embed
    pub async fn followup_component_interaction(
        &self,
        ctx: impl CacheHttp,
        interaction: &MessageComponentInteraction,
        extra: impl for<'b> FnOnce(&'b mut EditInteractionResponse),
    ) -> serenity::Result<Message> {
        let embeds = self.create_embeds();
        let mut message = interaction
            .edit_original_interaction_response(&ctx.http(), |message| {
                message.add_embeds(embeds.clone());
                extra(message);
                message
            })
            .await?;

        // cursed - have to send twice because we can't edit attachments in edit_original_interaction_response
        message
            .edit(ctx, |msg| {
                msg.set_embeds(embeds);
                msg.remove_all_attachments();
                for image in &*self.attachments.read().unwrap() {
                    msg.attachment(image.clone());
                }
                msg
            })
            .await?;

        Ok(message)
    }

    /// Send a message in a channel with this embed
    pub async fn message(
        &self,
        http: impl AsRef<Http>,
        channel_id: ChannelId,
    ) -> serenity::Result<Message> {
        channel_id
            .send_message(http, |mut message| {
                message.add_embeds(self.create_embeds());
                for image in &*self.attachments.read().unwrap() {
                    message = message.add_file(image.clone());
                }
                message
            })
            .await
    }

    /// Send a webhook with this embed
    ///
    /// If `token` is `None`, it will be retrieved from the cache or fetched.
    pub async fn webhook(
        &self,
        http: impl AsRef<Http>,
        webhook_id: u64,
        token: Option<String>,
    ) -> serenity::Result<Message> {
        let token = get_webhook_token_if_missing(&http, webhook_id, token).await?;

        send_webhook(http, webhook_id, &token, |mut message| {
            message.add_embeds(self.create_embeds());
            for image in &*self.attachments.read().unwrap() {
                message = message.add_file(image.clone());
            }
            message
        })
        .await
    }

    pub async fn message_edit(
        &self,
        http: impl AsRef<Http>,
        channel_id: ChannelId,
        message_id: u64,
    ) -> serenity::Result<Message> {
        channel_id
            .edit_message(http, message_id, |mut message| {
                message.add_embeds(self.create_embeds());
                message.remove_all_attachments();
                for image in &*self.attachments.read().unwrap() {
                    message = message.attachment(image.clone());
                }
                message
            })
            .await
    }

    pub async fn webhook_edit(
        &self,
        http: impl AsRef<Http>,
        webhook_id: u64,
        message_id: u64,
        token: Option<String>,
    ) -> serenity::Result<()> {
        let token = get_webhook_token_if_missing(&http, webhook_id, token).await?;

        edit_webhook(http, webhook_id, &token, message_id, |mut message| {
            message.add_embeds(self.create_embeds());
            message.remove_all_attachments();
            for image in &*self.attachments.read().unwrap() {
                message = message.attachment(image.clone());
            }
            message
        })
        .await
    }

    pub fn is_online(&self) -> bool {
        matches!(self.results, PingResults::Ok { .. })
    }

    pub fn is_bedrock(&self) -> bool {
        self.bedrock
    }

    pub fn data(&self) -> &PingResults {
        &self.results
    }

    pub fn ip(&self) -> &str {
        &self.address.0
    }

    pub fn port(&self) -> u16 {
        self.address.1
    }

    pub fn address_ref(&self) -> (&str, u16) {
        (&self.address.0, self.address.1)
    }

    /// Log information about this ping for statistics shown in the future.
    pub async fn log_ping(&self, db_pool: &PgPool) -> sqlx::Result<()> {
        let data = ServerPing {
            is_online: self.is_online(),
            players_online: match &self.results {
                PingResults::Ok { server_info, .. } => {
                    server_info.players.as_ref().map(|p| p.online)
                }
                _ => None,
            }
            .unwrap_or(0),
        };
        HistoricalData::update(self.address_ref(), self.bedrock, data, db_pool).await
    }

    /// Retrieve statistics for this server and display them in the embed.
    pub async fn add_statistics(&mut self, db_pool: &PgPool) -> sqlx::Result<()> {
        self.server_history =
            Some(HistoricalData::for_server(self.address_ref(), self.is_bedrock(), db_pool).await?);
        Ok(())
    }
}

fn parse_favicon(favicon: String) -> Option<AttachmentType<'static>> {
    const IMAGE_BASE: &str = "data:image/png;base64,";
    let image_url = favicon.strip_prefix(IMAGE_BASE)?;
    let data = BASE64.decode(image_url).ok()?;
    Some(AttachmentType::Bytes {
        data: Cow::Owned(data),
        filename: THUMBNAIL_FILENAME.to_string(),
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
                colors.iter().fold(String::new(), |mut codes, color| {
                    write!(codes, "\x1b[{}m", color).unwrap();
                    codes
                })
            } else {
                String::default()
            }
        })
        .trim()
        .to_string();

    text
}

fn parse_color_string(color: &str) -> Option<nu_ansi_term::Color> {
    use nu_ansi_term::Color::*;
    match color {
        "black" | "dark_gray" => Some(Black),
        "dark_blue" | "blue" => Some(Blue),
        "dark_green" | "green" => Some(Green),
        "dark_aqua" | "aqua" => Some(Cyan),
        "dark_red" | "red" => Some(Red),
        "dark_purple" | "light_purple" => Some(Purple),
        "gold" | "yellow" => Some(Yellow),
        "gray" => Some(Default),
        "white" => Some(White),
        hex_code if !hex_code.is_empty() => {
            let color = color.trim_start_matches('#');
            let color = format!("{:0>6}", color); // pad with zeros if less than 6 digits

            let r = u8::from_str_radix(&color[0..2], 16).ok()?;
            let g = u8::from_str_radix(&color[2..4], 16).ok()?;
            let b = u8::from_str_radix(&color[4..6], 16).ok()?;

            Some(Fixed(nearest_color(r, g, b)))
        }
        _ => None,
    }
}

fn nearest_color(tr: u8, tg: u8, tb: u8) -> u8 {
    static DISCORD_ANSI_COLORS: &[(u8, Rgb)] = &[
        (30, Rgb::new(0x4f, 0x54, 0x5c)),
        (31, Rgb::new(0xdc, 0x32, 0x2f)),
        (32, Rgb::new(0x85, 0x99, 0x00)),
        (33, Rgb::new(0xb5, 0x89, 0x00)),
        (34, Rgb::new(0x26, 0x8b, 0xd2)),
        (35, Rgb::new(0xd3, 0x36, 0x82)),
        (36, Rgb::new(0x2a, 0xa1, 0x98)),
        (37, Rgb::new(0xff, 0xff, 0xff)),
    ];

    let mut nearest = 0;
    let mut smallest_distance = std::f64::MAX;

    for &(code, Rgb { r, g, b }) in DISCORD_ANSI_COLORS {
        let dr = tr as f64 - r as f64;
        let dg = tg as f64 - g as f64;
        let db = tb as f64 - b as f64;
        let distance = (dr * dr + dg * dg + db * db).sqrt();

        if distance < smallest_distance {
            smallest_distance = distance;
            nearest = code;
        }
    }

    nearest
}

/// Recursively flattens a fancy text object into a list of components, extracting
/// text components from "extra" fields and applying inherited properties.
fn flatten_fancy_text(parent: FancyText) -> Vec<FancyText> {
    let mut flattened = vec![parent];
    let extra = flattened[0].extra.take().unwrap_or_default();
    for component in extra {
        let mut normalized = FancyText::from(component);
        let parent = &flattened[0];
        normalized.bold = parent.bold.or(normalized.bold);
        normalized.italic = parent.italic.or(normalized.italic);
        normalized.underlined = parent.underlined.or(normalized.underlined);
        normalized.strikethrough = parent.strikethrough.or(normalized.strikethrough);
        normalized.obfuscated = parent.obfuscated.or(normalized.obfuscated);
        normalized.color = parent.color.clone().or_else(|| normalized.color.clone());
        flattened.extend(flatten_fancy_text(normalized));
    }
    flattened
}

fn format_ansi_code_block(source: FancyText) -> String {
    let flattened = flatten_fancy_text(source);
    let styled = flattened
        .into_iter()
        .flat_map(|component| {
            let text = component.text?;
            let mut style = Style::new();

            if component.strikethrough.unwrap_or_default() {
                style.is_strikethrough = true;
            }

            if component.underlined.unwrap_or_default() {
                style.is_underline = true;
            }

            if component.italic.unwrap_or_default() {
                style.is_italic = true;
            }

            if component.bold.unwrap_or_default() {
                style.is_bold = true;
            }

            if let Some(color) = component.color {
                style.foreground = parse_color_string(&color);
            }

            Some(style.paint(text).to_string())
        })
        .collect();
    format_legacy_text(styled)
}

pub fn split_address(full_address: &str) -> Option<(String, u16)> {
    let mut address_parts = full_address.rsplit(':');
    let port = address_parts.next()?.parse().ok()?;
    let address = address_parts.rev().collect::<String>();
    Some((address, port))
}

pub fn parse_address(address_string: &str, bedrock: bool) -> (String, u16) {
    match split_address(address_string) {
        Some(value) => value,
        None => (
            address_string.to_string(),
            if bedrock { BEDROCK_PORT } else { JAVA_PORT },
        ),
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

async fn get_webhook_token_if_missing(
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

struct PlayerCount(u32, u32);

impl PlayerCount {
    /// Format a number using thin spaces to break up decimals.
    /// Example: 1 000 000
    fn format_number(num: u32) -> String {
        num.to_string()
            .chars()
            .rev()
            .collect::<Vec<_>>()
            .chunks(3)
            .map(|chunk| chunk.iter().collect::<String>())
            .collect::<Vec<_>>()
            .join("\u{2009}")
            .chars()
            .rev()
            .collect::<String>()
    }
}

impl Display for PlayerCount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (online, max) = (Self::format_number(self.0), Self::format_number(self.1));
        write!(f, "{online} / {max}")
    }
}

#[cfg(test)]
mod tests {
    use super::PlayerCount;

    #[test]
    fn test_single_digit() {
        assert_eq!(PlayerCount::format_number(0), "0");
        assert_eq!(PlayerCount::format_number(5), "5");
        assert_eq!(PlayerCount::format_number(9), "9");
    }

    #[test]
    fn test_double_digits() {
        assert_eq!(PlayerCount::format_number(10), "10");
        assert_eq!(PlayerCount::format_number(42), "42");
        assert_eq!(PlayerCount::format_number(99), "99");
    }

    #[test]
    fn test_triple_digits() {
        assert_eq!(PlayerCount::format_number(100), "100");
        assert_eq!(PlayerCount::format_number(123), "123");
        assert_eq!(PlayerCount::format_number(999), "999");
    }

    #[test]
    fn test_large_numbers() {
        assert_eq!(PlayerCount::format_number(1000), "1\u{2009}000");
        assert_eq!(PlayerCount::format_number(123456), "123\u{2009}456");
        assert_eq!(
            PlayerCount::format_number(987654321),
            "987\u{2009}654\u{2009}321"
        );
    }
}
