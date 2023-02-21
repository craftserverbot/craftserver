use lazy_static::lazy_static;
use sentry::{
    protocol::{AppContext, Context},
    Hub, Level, Scope, ScopeGuard,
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
use std::{
    collections::{BTreeMap, HashMap},
    str::FromStr,
    sync::Arc,
    time::Duration,
};
use strum_macros::{AsRefStr, Display, EnumIter, EnumMessage, EnumString, EnumVariantNames};

pub mod feed_utils;
pub mod models;
pub mod task_pool;

pub type CommandOptions<'a> = HashMap<&'a str, &'a CommandDataOption>;

pub fn create_command_options(options: &[CommandDataOption]) -> CommandOptions {
    let mut map = HashMap::with_capacity(options.len());
    for option in options {
        map.insert(option.name.as_str(), option);
    }
    map
}

pub const INVALID_REQUEST: &str = "failed: invalid request";
pub const DEBUG_MODE_ONLY: &str = "failed: this command can only be run in debug mode";
pub const INTERNAL_ERROR: &str = "Oops - There was a problem while running this command.\nTo help us diagnose what went wrong, you can:\n> 1. Join the support server using the link in CraftServer's profile, and\n> 2. explain what you were doing when this happened.";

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

#[derive(Debug, EnumString, AsRefStr, EnumVariantNames, Copy, Clone, PartialEq, Eq)]
#[strum(serialize_all = "kebab-case")]
pub enum BuildProfile {
    Official,
    Developer,
    // Public,
}

impl BuildProfile {
    pub fn get() -> Self {
        lazy_static! {
            static ref PROFILE: BuildProfile = BuildProfile::from_str(env!("BUILD_PROFILE"))
                .expect("an invalid BUILD_PROFILE was set during compilation");
        }

        *PROFILE
    }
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
            elytra_ping: format!(
                "{} ({})",
                env!("elytra-ping_VERSION"),
                env!("elytra_ping_GIT_REF")
            ),
            server_mappings: server_mappings::VERSION.to_string(),
        }
    }
}

pub fn get_version_string() -> String {
    let versions = BotVersions::get();
    let profile = BuildProfile::get();

    format!(
        "CraftServer: {}, {} build\nElytra Ping: {}\nLunar Client server mappings: {}",
        versions.craftserver,
        profile.as_ref(),
        versions.elytra_ping,
        versions.server_mappings
    )
}

pub trait AsI64 {
    fn to_i64(self) -> i64;
}

impl AsI64 for u64 {
    fn to_i64(self) -> i64 {
        self.try_into().expect("too big to cast to i64")
    }
}

pub trait AsU64 {
    fn to_u64(self) -> u64;
}

impl AsU64 for i64 {
    fn to_u64(self) -> u64 {
        self.try_into().expect("cannot cast negative to u64")
    }
}

pub trait AsI32 {
    fn to_i32(self) -> i32;
}

impl AsI32 for u16 {
    fn to_i32(self) -> i32 {
        self.into()
    }
}

pub trait AsU16 {
    fn to_u16(self) -> u16;
}

impl AsU16 for i32 {
    fn to_u16(self) -> u16 {
        self.try_into().expect("cannot represent as u16")
    }
}

#[must_use]
pub fn configure_sentry_command_info(
    command: &CommandData,
    user: &User,
    guild_id: Option<GuildId>,
) -> ScopeGuard {
    let sentry_hub = Hub::current();
    let scope = sentry_hub.push_scope();

    sentry_hub.configure_scope(|scope| {
        let build_type = BuildProfile::get().as_ref().to_string();
        let version = env!("craftserver_VERSION").to_string();
        let build = env!("GIT_REF").to_string();

        scope.set_context(
            "bot",
            Context::App(Box::new(AppContext {
                build_type: Some(build_type),
                app_version: Some(version),
                app_build: Some(build),
                ..Default::default()
            })),
        );

        let mut command_info = BTreeMap::new();
        command_info.insert(
            "name".to_string(),
            to_value(create_command_string(&command.name, &command.options)).unwrap(),
        );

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

pub fn create_command_string(base_name: &str, mut options: &[CommandDataOption]) -> String {
    let mut name = base_name.to_string();

    loop {
        let subcommand = options.iter().find(|opt| {
            opt.kind == CommandOptionType::SubCommand
                || opt.kind == CommandOptionType::SubCommandGroup
        });

        if let Some(subcommand) = subcommand {
            name = format!("{name} {}", subcommand.name);
            options = &subcommand.options;
        } else {
            return name;
        }
    }
}
