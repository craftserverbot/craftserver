use async_trait::async_trait;
use craftserver::CommandOptions;
use serenity::builder::CreateApplicationCommand;

pub mod testcommand;
pub mod view;

#[async_trait]
pub trait CommandInfo: Sync + Send {
    fn get_name(&self) -> &'static str;
    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommand,
    ) -> &'a mut CreateApplicationCommand;
    async fn run(&self, options: CommandOptions<'_>) -> String;
}
