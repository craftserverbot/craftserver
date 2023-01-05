use async_trait::async_trait;
use craftserver::CommandOptions;
use serenity::{
    builder::CreateApplicationCommand,
    model::prelude::interaction::application_command::ApplicationCommandInteraction,
    prelude::Context,
};

use super::{CommandInfo, CommandResponse};

const NAME: &str = "testcommand";

pub struct TestcommandCommand;

#[async_trait]
impl CommandInfo for TestcommandCommand {
    fn get_name(&self) -> &'static str {
        NAME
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
        _interaction: &ApplicationCommandInteraction,
        _options: CommandOptions<'a>,
    ) -> CommandResponse<'a> {
        CommandResponse::Message(Box::new(|message| {
            message.content("Hey, I'm alive!".to_string())
        }))
    }
}
