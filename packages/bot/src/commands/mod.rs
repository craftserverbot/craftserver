use std::{collections::HashMap, sync::Arc};

use crate::utils::{map_named, CommandOptions, Named};
use async_trait::async_trait;
use serenity::{
    builder::{
        CreateApplicationCommand, CreateApplicationCommandOption, CreateAutocompleteResponse,
        CreateInteractionResponseData,
    },
    model::prelude::interaction::{
        application_command::ApplicationCommandInteraction, autocomplete::AutocompleteInteraction,
    },
    prelude::Context,
};

use crate::Bot;

pub mod botinfo;
pub mod feed;
pub mod view;
pub mod view_bedrock;

pub enum CommandResponse<'a> {
    Defer,
    Message(
        Box<
            dyn Send
                + for<'b> FnOnce(
                    &'b mut CreateInteractionResponseData<'a>,
                ) -> &'b mut CreateInteractionResponseData<'a>,
        >,
    ),
}

impl<T: ToString> From<T> for CommandResponse<'_> {
    fn from(s: T) -> Self {
        let content = s.to_string();
        Self::Message(Box::new(move |msg| msg.content(content)))
    }
}

pub type AutocompleteResponse =
    Box<dyn Send + FnOnce(&mut CreateAutocompleteResponse) -> &mut CreateAutocompleteResponse>;

pub enum CommandType {
    Standard,
    DebugOnly,
    AdminOnly,
}

#[async_trait]
pub trait CommandInfo: Sync + Send + Named {
    fn new(bot: Arc<Bot>) -> Self
    where
        Self: Sized;

    fn subcommands(_bot: Arc<Bot>) -> Vec<Box<dyn Subcommand>>
    where
        Self: Sized,
    {
        Vec::new()
    }

    fn get_subcommands(bot: Arc<Bot>) -> HashMap<&'static str, Box<dyn Subcommand>>
    where
        Self: Sized,
    {
        map_named(Self::subcommands(bot))
    }

    fn command_type(&self) -> CommandType {
        CommandType::Standard
    }

    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommand,
    ) -> &'a mut CreateApplicationCommand;

    async fn run<'a>(
        &self,
        ctx: &Context,
        interaction: &'a ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>>;

    #[allow(unused_variables)]
    async fn autocomplete<'a>(
        &self,
        ctx: &Context,
        interaction: &'a AutocompleteInteraction,
        options: CommandOptions<'a>,
    ) -> Option<AutocompleteResponse> {
        None
    }
}

#[async_trait]
pub trait Subcommand: Sync + Send + Named {
    fn new(bot: Arc<Bot>) -> Self
    where
        Self: Sized;

    fn subcommands(_bot: Arc<Bot>) -> Vec<Box<dyn Subcommand>>
    where
        Self: Sized,
    {
        Vec::new()
    }

    /// Get the subcommands from the subcommands method mapped by their name to their value
    fn get_subcommands(bot: Arc<Bot>) -> HashMap<&'static str, Box<dyn Subcommand>>
    where
        Self: Sized,
    {
        map_named(Self::subcommands(bot))
    }

    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommandOption,
    ) -> &'a mut CreateApplicationCommandOption;

    async fn run<'a>(
        &self,
        ctx: &Context,
        interaction: &'a ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>>;

    #[allow(unused_variables)]
    async fn autocomplete<'a>(
        &self,
        ctx: &Context,
        interaction: &'a AutocompleteInteraction,
        options: CommandOptions<'a>,
    ) -> Option<AutocompleteResponse> {
        None
    }
}
