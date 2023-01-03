use async_trait::async_trait;
use craftserver::CommandOptions;
use serenity::builder::CreateApplicationCommand;

use super::CommandInfo;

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

    async fn run(&self, _options: CommandOptions<'_>) -> String {
        "Hey, I'm alive!".to_string()
    }
}
