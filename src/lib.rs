use serenity::model::prelude::interaction::application_command::CommandDataOption;
use std::collections::HashMap;

pub mod models;

pub type CommandOptions<'a> = HashMap<&'a str, &'a CommandDataOption>;

pub fn create_command_options(options: &[CommandDataOption]) -> CommandOptions {
    let mut map = HashMap::with_capacity(options.len());
    for option in options {
        map.insert(option.name.as_str(), option);
    }
    map
}

pub const INVALID_REQUEST: &str = "failed: invalid request";
