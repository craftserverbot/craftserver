use async_trait::async_trait;
use craftserver::CommandOptions;
use serenity::{
    builder::{CreateApplicationCommand, CreateInteractionResponseData},
    model::prelude::interaction::application_command::ApplicationCommandInteraction,
    prelude::Context,
};

pub mod activate_feeds;
pub mod create_feed;
pub mod testcommand;
pub mod view;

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

#[async_trait]
pub trait CommandInfo: Sync + Send {
    fn get_name(&self) -> &'static str;
    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommand,
    ) -> &'a mut CreateApplicationCommand;
    async fn run<'a>(
        &self,
        ctx: &Context,
        interaction: &ApplicationCommandInteraction,
        options: CommandOptions<'a>,
    ) -> CommandResponse<'a>;
}
