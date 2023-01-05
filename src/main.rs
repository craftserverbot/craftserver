pub mod commands;

use std::collections::HashMap;
use std::env;
use std::sync::Arc;

use commands::activate_feeds::ActivateFeedsCommand;
use commands::create_feed::CreateFeedCommand;
use commands::testcommand::TestcommandCommand;
use commands::view::ViewCommand;
use commands::CommandInfo;
use craftserver::create_command_options;
use serenity::async_trait;
use serenity::builder::CreateApplicationCommands;
use serenity::model::application::command::Command;
use serenity::model::application::interaction::{Interaction, InteractionResponseType};
use serenity::model::gateway::Ready;
use serenity::model::id::GuildId;
use serenity::model::prelude::interaction::application_command::ApplicationCommandInteraction;
use serenity::prelude::*;
use sqlx::postgres::PgPoolOptions;
use sqlx::{Pool, Postgres};
use tokio::sync::RwLock;

use crate::commands::CommandResponse;

pub type Commands = HashMap<&'static str, Box<dyn CommandInfo>>;

struct Handler {
    pub commands: Arc<RwLock<Commands>>,
    pub db_pool: Pool<Postgres>,
}

impl Handler {
    fn get_commands(db: &Pool<Postgres>) -> Vec<Box<dyn CommandInfo>> {
        vec![
            Box::new(TestcommandCommand),
            Box::new(ViewCommand),
            Box::new(CreateFeedCommand {
                db_pool: db.clone(),
            }),
            Box::new(ActivateFeedsCommand {
                db_pool: db.clone(),
            }),
        ]
    }

    pub fn new(db: Pool<Postgres>) -> Self {
        let mut command_info = HashMap::new();
        for command in Handler::get_commands(&db) {
            command_info.insert(command.get_name(), command);
        }
        let command_info = Arc::new(RwLock::new(command_info));
        Handler {
            commands: command_info,
            db_pool: db,
        }
    }
}

#[async_trait]
impl EventHandler for Handler {
    async fn interaction_create(&self, ctx: Context, interaction: Interaction) {
        if let Interaction::ApplicationCommand(interaction) = interaction {
            println!("Received command interaction: {:#?}", interaction);

            let commands = Arc::clone(&self.commands);

            tokio::spawn(async move {
                let commands = commands.read().await;

                async fn get_response<'a>(
                    commands: &'a Commands,
                    ctx: &Context,
                    interaction: &'a ApplicationCommandInteraction,
                ) -> CommandResponse<'a> {
                    let Some(command_info) = commands.get(interaction.data.name.as_str()) else {
                        return CommandResponse::Message(Box::new(|message| message.content("not implemented :(".to_string())));
                    };
                    command_info
                        .run(
                            ctx,
                            interaction,
                            create_command_options(&interaction.data.options),
                        )
                        .await
                }

                let content = get_response(&commands, &ctx, &interaction).await;

                if let Err(why) = interaction
                    .create_interaction_response(&ctx.http, |response| match content {
                        CommandResponse::Defer => {
                            response.kind(InteractionResponseType::DeferredChannelMessageWithSource)
                        }
                        CommandResponse::Message(builder) => response
                            .kind(InteractionResponseType::ChannelMessageWithSource)
                            .interaction_response_data(builder),
                    })
                    .await
                {
                    println!("Cannot respond to slash command: {}", why);
                }
            });
        }
    }

    async fn ready(&self, ctx: Context, ready: Ready) {
        println!("{} is connected!", ready.user.name);
        let commands = self.commands.read().await;

        fn register_commands<'a>(
            commands: &HashMap<&str, Box<dyn CommandInfo>>,
            commands_builder: &'a mut CreateApplicationCommands,
        ) -> &'a mut CreateApplicationCommands {
            for (_, command_info) in commands.iter() {
                commands_builder
                    .create_application_command(|command| command_info.register(command));
            }
            commands_builder
        }

        let guild_id = env::var("GUILD_ID");
        if let Ok(guild_id) = guild_id {
            let guild_id = GuildId(guild_id.parse().expect("GUILD_ID must be an integer"));
            let commands = guild_id
                .set_application_commands(&ctx.http, |commands_builder| {
                    register_commands(&commands, commands_builder)
                })
                .await
                .unwrap();

            println!(
                "Published {} application commands to {guild_id}",
                commands.len()
            );
        } else {
            let commands =
                Command::set_global_application_commands(&ctx.http, |commands_builder| {
                    register_commands(&commands, commands_builder)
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

    let token = env::var("DISCORD_TOKEN").expect("Expected a token in the environment");
    let db_url = env::var("DATABASE_URL").expect("Expected a database url in the environment");

    let db_pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&db_url)
        .await
        .expect("failed to connect to database");

    sqlx::migrate!()
        .run(&db_pool)
        .await
        .expect("failed to run migrations");

    // Build our client.
    let mut client = Client::builder(token, GatewayIntents::empty())
        .event_handler(Handler::new(db_pool))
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
