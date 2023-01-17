use serenity::{
    model::prelude::interaction::application_command::CommandDataOption, prelude::RwLock,
};
use std::{collections::HashMap, sync::Arc, time::Duration};
use strum_macros::{Display, EnumIter, EnumMessage, EnumString};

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

#[derive(Display, EnumString, PartialEq, Eq, EnumMessage, EnumIter)]
#[strum(serialize_all = "kebab-case")]
pub enum GuildFeature {
    #[strum(message = "standard-style feeds")]
    StandardFeeds,
    #[strum(message = "edit-style feeds")]
    EditFeeds,
}
