use serenity::{
    builder::CreateApplicationCommand,
    model::prelude::interaction::application_command::CommandDataOption,
};

pub mod testcommand;

pub trait CommandInfo: Sync + Send {
    fn get_name(&self) -> &'static str;
    fn register<'a>(
        &self,
        command: &'a mut CreateApplicationCommand,
    ) -> &'a mut CreateApplicationCommand;
    fn run(&self, options: &[CommandDataOption]) -> String;
}
