use std::sync::Arc;

use async_trait::async_trait;
use craftserver::{CommandOptions, Named};
use serenity::{
    builder::CreateApplicationCommand,
    model::prelude::interaction::application_command::ApplicationCommandInteraction,
    prelude::Context,
};

use crate::Bot;

use super::{CommandInfo, CommandResponse};

const NAME: &str = "testcommand";

pub struct TestcommandCommand;

impl Named for TestcommandCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }
}

#[async_trait]
impl CommandInfo for TestcommandCommand {
    fn new(_bot: Arc<Bot>) -> Self {
        Self
    }

    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommand,
    ) -> &'a mut CreateApplicationCommand {
        command.name(NAME).description("A ping command")
    }

    async fn run<'a>(
        &self,
        _ctx: &Context,
        _interaction: &'a ApplicationCommandInteraction,
        _options: CommandOptions<'a>,
    ) -> Option<CommandResponse<'a>> {
        Some(CommandResponse::Message(Box::new(|message| {
            message.content("Hey, I'm alive!".to_string())
        })))
    }
}
