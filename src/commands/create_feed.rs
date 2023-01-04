use async_trait::async_trait;
use craftserver::CommandOptions;
use serenity::builder::CreateApplicationCommand;
use sqlx::PgPool;

use super::{CommandInfo, CommandResponse};

const NAME: &str = "create-feed";

pub struct CreateFeedCommand {
    pub db_pool: PgPool,
}

#[async_trait]
impl CommandInfo for CreateFeedCommand {
    fn get_name(&self) -> &'static str {
        NAME
    }

    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommand,
    ) -> &'a mut CreateApplicationCommand {
        command.name(NAME).description("Create a feed")
    }

    async fn run<'a>(&self, _options: CommandOptions<'a>) -> CommandResponse<'a> {
        CommandResponse::Message(Box::new(|message| {
            message.content("Hey, I'm alive!".to_string())
        }))
    }
}
