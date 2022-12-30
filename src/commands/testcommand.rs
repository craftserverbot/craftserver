use serenity::builder::CreateApplicationCommand;
use serenity::model::prelude::interaction::application_command::CommandDataOption;

use super::CommandInfo;

const NAME: &str = "testcommand";

pub struct Testcommand;

impl CommandInfo for Testcommand {
    fn get_name(&self) -> &'static str {
        NAME
    }

    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommand,
    ) -> &'a mut CreateApplicationCommand {
        command.name(NAME).description("A ping command")
    }

    fn run(&self, _options: &[CommandDataOption]) -> String {
        "Hey, I'm alive!".to_string()
    }
}
