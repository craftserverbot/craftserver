use std::{env, str::FromStr, sync::OnceLock};

use craftserver_utils::{AsI64, AsU64};
use dashmap::DashMap;
use serde_json::Value;
use serenity::{
    builder::CreateComponents,
    http::Http,
    model::{channel::AttachmentType, prelude::component::ButtonStyle},
};

pub mod feeds;
pub mod string;

pub static WEBHOOK_TOKEN_CACHE: OnceLock<DashMap<i64, String>> = OnceLock::new();

use std::{
    collections::{BTreeMap, HashMap},
    fmt::Write,
    sync::Arc,
    time::Duration,
};

use indoc::indoc;
use sentry::{
    protocol::{AppContext, Context},
    Hub, Level, ScopeGuard,
};
use serde_json::to_value;
use serenity::{
    model::{
        prelude::{
            command::CommandOptionType,
            interaction::application_command::{CommandData, CommandDataOption},
            GuildId,
        },
        user::User,
    },
    prelude::RwLock,
};

pub type CommandOptions<'a> = HashMap<&'a str, &'a CommandDataOption>;

pub fn create_command_options(options: &[CommandDataOption]) -> CommandOptions {
    let mut map = HashMap::with_capacity(options.len());
    for option in options {
        map.insert(option.name.as_str(), option);
    }
    map
}

//pub const INVALID_REQUEST: &str = "failed: invalid request";
pub const DEBUG_MODE_ONLY: &str = "failed: this command can only be run in debug mode";
pub const INTERNAL_ERROR: &str = indoc! {"
    Oops - There was a problem while running this command. \
    We've logged some extra data so we can investigate what happened. \
    In the meantime, we kindly ask that you take a few minutes to:
    1. join our support server using the link below and
    2. tell us what you were doing when this happened.
"};
pub const INVALID_AUTOCOMPLETION: &str =
    ":thinking: Please select an option using the autocomplete menu";
pub const MISSING_FEED: &str = ":x: This feed no longer exists";

pub trait DurationExt {
    fn from_mins(mins: u64) -> Self;
    // fn from_hours(hours: u64) -> Self;
}

impl DurationExt for Duration {
    fn from_mins(mins: u64) -> Self {
        const MINUTE_LENGTH: u64 = 60;
        Duration::from_secs(mins * MINUTE_LENGTH)
    }
}

pub trait Named {
    fn get_name(&self) -> &'static str;
}

impl<T: Named + ?Sized> Named for Box<T> {
    fn get_name(&self) -> &'static str {
        (**self).get_name()
    }
}

impl<T: Named + ?Sized> Named for Box<Arc<RwLock<T>>> {
    fn get_name(&self) -> &'static str {
        (**self).blocking_read().get_name()
    }
}

pub fn map_named<T>(named_values: Vec<T>) -> HashMap<&'static str, T>
where
    T: Named,
{
    let mut named_value_map = HashMap::new();
    for value in named_values.into_iter() {
        named_value_map.insert(value.get_name(), value);
    }
    named_value_map
}

#[derive(Debug)]
pub struct BotVersions {
    pub craftserver: String,
    pub elytra_ping: String,
    pub server_mappings: String,
}

impl BotVersions {
    pub fn get() -> Self {
        Self {
            craftserver: format!("{} ({})", env!("craftserver_VERSION"), env!("GIT_REF")),
            elytra_ping: env!("elytra-ping_VERSION").to_string(),
            server_mappings: env!("server-mappings_VERSION").to_string(),
        }
    }
}

pub fn get_version_string() -> String {
    let versions = BotVersions::get();

    format!(
        "CraftServer: {}\nElytra Ping: {}\nLunar Client server mappings: {}",
        versions.craftserver, versions.elytra_ping, versions.server_mappings
    )
}

#[must_use]
pub fn configure_sentry_command_info(
    command: &str,
    user: &User,
    guild_id: Option<GuildId>,
) -> ScopeGuard {
    let sentry_hub = Hub::current();
    let scope = sentry_hub.push_scope();

    sentry_hub.configure_scope(|scope| {
        let version = env!("craftserver_VERSION").to_string();
        let build = env!("GIT_REF").to_string();

        scope.set_context(
            "bot",
            Context::App(Box::new(AppContext {
                app_version: Some(version),
                app_build: Some(build),
                ..Default::default()
            })),
        );

        let mut command_info = BTreeMap::new();
        command_info.insert("name".to_string(), to_value(command).unwrap());

        command_info.insert(
            "guild".to_string(),
            to_value(
                guild_id
                    .map(|id| id.0.to_string())
                    .unwrap_or_else(|| "none".to_string()),
            )
            .unwrap(),
        );

        scope.set_context("command", sentry::protocol::Context::Other(command_info));

        scope.set_user(Some(sentry::User {
            id: Some(user.id.0.to_string()),
            username: Some(user.tag()),
            ..Default::default()
        }));

        scope.set_level(Some(Level::Error))
    });

    scope
}

pub fn create_command_string(data: &CommandData) -> String {
    let mut name = format!("/{}", data.name);
    let mut options = &data.options;

    let full_name = loop {
        let subcommand = options.iter().find(|opt| {
            opt.kind == CommandOptionType::SubCommand
                || opt.kind == CommandOptionType::SubCommandGroup
        });

        if let Some(subcommand) = subcommand {
            name = format!("{name} {}", subcommand.name);
            options = &subcommand.options;
        } else {
            break name;
        }
    };

    options.iter().fold(full_name, |mut info, option| {
        write!(
            info,
            " {}={}",
            option.name,
            option.value.as_ref().unwrap_or(&Value::Null)
        )
        .unwrap();
        info
    })
}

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

pub fn add_support_server_button(components: &mut CreateComponents) -> &mut CreateComponents {
    if let Ok(support_server) = env::var("SUPPORT_SERVER") {
        components.create_action_row(|action_row| {
            action_row.create_button(|button| {
                button
                    .label("Support Server")
                    .url(support_server)
                    .style(ButtonStyle::Link)
            })
        });
    }
    components
}

pub trait CommandOptionsExt<'a> {
    fn get_value(&'a self, name: &str) -> Option<&'a Value>;
    fn get_str(&'a self, name: &str) -> Option<&'a str> {
        self.get_value(name).and_then(|value| value.as_str())
    }
    fn get_string(&'a self, name: &str) -> Option<String> {
        self.get_str(name).map(|s| s.to_owned())
    }
    fn get_from_str<T>(&'a self, name: &str) -> Result<Option<T>, T::Err>
    where
        T: FromStr,
    {
        self.get_str(name).map(|s| s.parse()).transpose()
    }
    fn get_snowflake(&'a self, name: &str) -> Option<u64> {
        self.get_from_str::<u64>(name).ok().flatten()
    }
    fn get_snowflake_i64(&'a self, name: &str) -> Option<i64> {
        self.get_snowflake(name).map(|id| id.to_i64())
    }
    fn get_bool(&'a self, name: &str) -> Option<bool> {
        self.get_value(name).and_then(|value| value.as_bool())
    }
}

impl<'a> CommandOptionsExt<'a> for CommandOptions<'a> {
    fn get_value(&self, name: &str) -> Option<&Value> {
        self.get(name).and_then(|option| option.value.as_ref())
    }
}

pub trait AttachmentTypeExt<'a> {
    fn filename(&'a self) -> Option<&'a str>;
}

impl<'a> AttachmentTypeExt<'a> for AttachmentType<'a> {
    fn filename(&'a self) -> Option<&'a str> {
        match self {
            AttachmentType::Bytes { filename, .. } => Some(filename.as_ref()),
            AttachmentType::File { filename, .. } => Some(filename.as_ref()),
            _ => None,
        }
    }
}
