pub mod commands;

use std::collections::HashMap;
use std::env;

use commands::testcommand::Testcommand;
use commands::CommandInfo;
use serenity::async_trait;
use serenity::builder::CreateApplicationCommands;
use serenity::model::application::command::Command;
use serenity::model::application::interaction::{Interaction, InteractionResponseType};
use serenity::model::gateway::Ready;
use serenity::model::id::GuildId;
use serenity::prelude::*;

struct Handler {
    pub command_info: HashMap<&'static str, Box<dyn CommandInfo>>,
}

impl Handler {
    fn get_commands() -> Vec<Box<dyn CommandInfo>> {
        vec![Box::new(Testcommand)]
    }

    pub fn new() -> Self {
        let mut command_info = HashMap::new();
        for command in Handler::get_commands() {
            command_info.insert(command.get_name(), command);
        }
        Handler { command_info }
    }
}

#[async_trait]
impl EventHandler for Handler {
    async fn interaction_create(&self, ctx: Context, interaction: Interaction) {
        if let Interaction::ApplicationCommand(command) = interaction {
            println!("Received command interaction: {:#?}", command);

            let content = self
                .command_info
                .get(command.data.name.as_str())
                .map(|command_info| command_info.run(&command.data.options))
                .unwrap_or_else(|| "not implemented :(".to_string());

            if let Err(why) = command
                .create_interaction_response(&ctx.http, |response| {
                    response
                        .kind(InteractionResponseType::ChannelMessageWithSource)
                        .interaction_response_data(|message| message.content(content))
                })
                .await
            {
                println!("Cannot respond to slash command: {}", why);
            }
        }
    }

    async fn ready(&self, ctx: Context, ready: Ready) {
        println!("{} is connected!", ready.user.name);

        fn register_commands<'a>(
            handler: &Handler,
            commands: &'a mut CreateApplicationCommands,
        ) -> &'a mut CreateApplicationCommands {
            for (_, command_info) in handler.command_info.iter() {
                commands.create_application_command(|command| command_info.register(command));
            }
            commands
        }

        let guild_id = env::var("GUILD_ID");
        if let Ok(guild_id) = guild_id {
            let guild_id = GuildId(guild_id.parse().expect("GUILD_ID must be an integer"));
            let commands = guild_id
                .set_application_commands(&ctx.http, |commands| register_commands(self, commands))
                .await
                .unwrap();

            println!(
                "Published {} application commands to {guild_id}",
                commands.len()
            );
        } else {
            let commands = Command::set_global_application_commands(&ctx.http, |commands| {
                register_commands(self, commands)
            })
            .await
            .unwrap();

            println!("Published {} global application commands", commands.len());
        }
    }
}

#[tokio::main]
async fn main() {
    dotenvy::dotenv().unwrap();

    // Configure the client with your Discord bot token in the environment.
    let token = env::var("DISCORD_TOKEN").expect("Expected a token in the environment");

    // Build our client.
    let mut client = Client::builder(token, GatewayIntents::empty())
        .event_handler(Handler::new())
        .await
        .expect("Error creating client");

    {
        let shard_manager = client.shard_manager.clone();

        tokio::spawn(async move {
            tokio::signal::ctrl_c()
                .await
                .expect("failed to listen for ctrl c");
            shard_manager.lock().await.shutdown_all().await;
        });
    }

    // Finally, start a single shard, and start listening to events.
    //
    // Shards will automatically attempt to reconnect, and will perform
    // exponential backoff until it reconnects.
    if let Err(why) = client.start().await {
        println!("Client error: {:?}", why);
    }
}
