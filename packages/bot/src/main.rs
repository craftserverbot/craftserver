pub mod commands;
pub mod services;
pub mod utils;

use std::{collections::HashMap, env, panic::AssertUnwindSafe, sync::Arc};

use crate::utils::{
    add_support_server_button, configure_sentry_command_info, create_command_options,
    create_command_string, get_version_string, map_named, INTERNAL_ERROR,
};
use chrono::{DateTime, Utc};
use commands::{
    botinfo::BotInfoCommand,
    feed::FeedCommand,
    view::{create_components, ViewCommand, VIEW_COMMAND_CACHE},
    CommandInfo,
};
use craftserver_models::guild::Guild as GuildModel;
use craftserver_utils::AsI64;
use futures::FutureExt;
use serenity::{
    async_trait,
    builder::CreateAutocompleteResponse,
    model::{
        application::{
            command::Command,
            interaction::{Interaction, InteractionResponseType},
        },
        gateway::Ready,
        prelude::{
            interaction::application_command::ApplicationCommandInteraction, Guild,
            UnavailableGuild,
        },
    },
    prelude::*,
};
use services::{feeds::FeedsService, server_list::ServerListService, Service};
use sqlx::{postgres::PgPoolOptions, Pool, Postgres};
use tokio::sync::RwLock;
use utils::feeds::embed::FeedEmbed;

use crate::commands::CommandResponse;

pub type Commands = HashMap<&'static str, Box<dyn CommandInfo + 'static>>;
pub type AllServices = HashMap<&'static str, Box<Arc<RwLock<dyn Service + 'static>>>>;

pub struct Bot {
    pub services: RwLock<Services>,
    pub db_pool: Pool<Postgres>,
    pub commands: RwLock<Commands>,
    pub start_time: DateTime<Utc>,
}

pub struct Services {
    pub all: AllServices,
    pub status_feed: Arc<RwLock<FeedsService>>,
    pub server_list: Arc<RwLock<ServerListService>>,
}

struct Handler {
    pub bot: Arc<Bot>,
}

impl Handler {
    fn get_commands(bot: Arc<Bot>) -> Commands {
        let services: Vec<Box<dyn CommandInfo>> = vec![
            Box::new(ViewCommand::new(bot.clone())),
            Box::new(FeedCommand::new(bot.clone())),
            Box::new(BotInfoCommand::new(bot)),
        ];

        map_named(services)
    }

    fn create_all_services(services: &mut Services) {
        let all_services: Vec<Box<Arc<RwLock<dyn Service>>>> = vec![
            Box::new(services.status_feed.clone()),
            Box::new(services.server_list.clone()),
        ];
        let all_services = map_named(all_services);
        services.all = all_services;
    }

    pub async fn new(db_pool: Pool<Postgres>) -> Self {
        let mut services = Services {
            all: HashMap::new(),
            status_feed: Arc::new(RwLock::new(FeedsService::new(db_pool.clone()))),
            server_list: Arc::new(RwLock::new(ServerListService::new(db_pool.clone()))),
        };

        let services = tokio::task::spawn_blocking(move || {
            Self::create_all_services(&mut services);
            services
        })
        .await
        .unwrap();

        let bot = Arc::new(Bot {
            db_pool,
            services: RwLock::new(services),
            commands: RwLock::new(HashMap::new()),
            start_time: Utc::now(),
        });

        let mut commands = bot.commands.write().await;
        *commands = Handler::get_commands(bot.clone());
        drop(commands);

        Handler { bot }
    }
}

#[async_trait]
impl EventHandler for Handler {
    async fn interaction_create(&self, ctx: Context, interaction: Interaction) {
        match interaction {
            Interaction::ApplicationCommand(interaction) => {
                let bot = Arc::clone(&self.bot);

                tokio::spawn(async move {
                    let command_string = create_command_string(&interaction.data);
                    eprintln!("Received command interaction: {command_string}");
                    let _scope = configure_sentry_command_info(
                        &command_string,
                        &interaction.user,
                        interaction.guild_id,
                    );

                    async fn get_response<'a>(
                        commands: &'a Commands,
                        ctx: &Context,
                        interaction: &'a ApplicationCommandInteraction,
                    ) -> Option<CommandResponse<'a>> {
                        let Some(command_info) = commands.get(interaction.data.name.as_str())
                        else {
                            return Some("This command is currently unavailable - please try again in a few moments.".into());
                        };

                        AssertUnwindSafe(command_info.run(
                            ctx,
                            interaction,
                            create_command_options(&interaction.data.options),
                        ))
                        .catch_unwind()
                        .await
                        .unwrap_or_else(|_| {
                            eprintln!("A command panicked - check Sentry for more info");
                            Some(CommandResponse::Message(Box::new(|message| {
                                message
                                    .content(INTERNAL_ERROR.to_string())
                                    .components(add_support_server_button)
                            })))
                        })
                    }

                    let commands = bot.commands.read().await;
                    let content = get_response(&commands, &ctx, &interaction).await;

                    if let Some(content) = content {
                        if let Err(why) = match content {
                            CommandResponse::Defer => {
                                interaction
                                    .create_interaction_response(&ctx.http, |response| {
                                        response.kind(
                                        InteractionResponseType::DeferredChannelMessageWithSource,
                                    )
                                    })
                                    .await
                            }
                            CommandResponse::Message(builder) => {
                                let safe_interaction = interaction.clone();
                                let result =
                                    AssertUnwindSafe(interaction.create_interaction_response(
                                        &ctx.http,
                                        |response| {
                                            response
                                            .kind(InteractionResponseType::ChannelMessageWithSource)
                                            .interaction_response_data(builder)
                                        },
                                    ))
                                    .catch_unwind()
                                    .await;

                                match result {
                                    Ok(result) => result,
                                    Err(_) => {
                                        eprintln!(
                                            "A command panicked - check Sentry for more info"
                                        );
                                        safe_interaction
                                            .create_interaction_response(&ctx.http, |response| {
                                                response
                                                    .kind(InteractionResponseType::ChannelMessageWithSource)
                                                    .interaction_response_data(|message| {
                                                        message.content(INTERNAL_ERROR.to_string())
                                                    })
                                            })
                                            .await
                                    }
                                }
                            }
                        } {
                            println!("Cannot respond to slash command: {why}");
                        }
                    }
                });
            }
            Interaction::Autocomplete(interaction) => {
                let bot = Arc::clone(&self.bot);

                tokio::spawn(async move {
                    let command_string = create_command_string(&interaction.data);
                    eprintln!("Received autocomplete interaction: {command_string}");
                    let _scope = configure_sentry_command_info(
                        &command_string,
                        &interaction.user,
                        interaction.guild_id,
                    );

                    let commands = bot.commands.read().await;
                    let command_info = commands.get(interaction.data.name.as_str());

                    if let Some(command_info) = command_info {
                        let options = create_command_options(&interaction.data.options);
                        let content = command_info.autocomplete(&ctx, &interaction, options).await;

                        if let Some(content) = content {
                            let mut response = CreateAutocompleteResponse::default();
                            content(&mut response);

                            interaction
                                .create_autocomplete_response(&ctx.http, |builder| {
                                    *builder = response.clone();
                                    builder
                                })
                                .await
                                .unwrap_or_else(|err| {
                                    panic!(
                                        "failed to respond to autocomplete: {err}, data: {response:?}"
                                    )
                                });
                        }
                    }
                });
            }
            Interaction::MessageComponent(interaction) => match &*interaction.data.custom_id {
                "Java" | "Bedrock" => {
                    let original = interaction.message.interaction.as_ref().unwrap();
                    let is_correct_user = original.user.id == interaction.user.id;
                    if !is_correct_user {
                        interaction
                                .create_interaction_response(&ctx.http, |response| {
                                    response
                                        .kind(InteractionResponseType::ChannelMessageWithSource)
                                        .interaction_response_data(|message| {
                                            message.content("The person who ran the command must perform this action.")
                                        })
                                })
                                .await
                                .expect("failed to respond to button press");
                    }

                    interaction.defer(&ctx.http).await.unwrap();
                    let bedrock = interaction.data.custom_id == "Bedrock";
                    let Some(address) = VIEW_COMMAND_CACHE.get(&original.id.0) else {
                        return;
                    };
                    let feed = FeedEmbed::new_from_address_str(&address, bedrock).await;
                    feed.followup_component_interaction(&ctx.http, &interaction, |msg| {
                        msg.set_components(create_components(bedrock));
                    })
                    .await
                    .unwrap();
                }
                _ => {}
            },
            _ => {}
        }
    }

    async fn ready(&self, ctx: Context, ready: Ready) {
        println!("{} is connected!", ready.user.name);

        // publish commands
        {
            let commands = self.bot.commands.read().await;

            let commands =
                Command::set_global_application_commands(&ctx.http, |commands_builder| {
                    for (_, command_info) in commands.iter() {
                        commands_builder
                            .create_application_command(|command| command_info.register(command));
                    }
                    commands_builder
                })
                .await
                .unwrap();

            println!("Published {} global application commands", commands.len());
        }

        // start services
        {
            let services = self.bot.services.read().await;

            for (name, service) in services.all.iter() {
                let mut service = service.write().await;
                match service.start(&ctx) {
                    Ok(_) => println!("started {name} service"),
                    Err(err) => eprintln!("failed to start {name} service: {err}"),
                };
            }
        }
    }

    async fn guild_create(&self, _ctx: Context, guild: Guild, is_new: bool) {
        if is_new {
            println!("info: joined guild {} (id = {})", guild.name, guild.id);
        }
        GuildModel::create_if_missing(&self.bot.db_pool, guild.id.0.to_i64())
            .await
            .expect("failed to create guild in database");
    }

    async fn guild_delete(&self, _ctx: Context, incomplete: UnavailableGuild, full: Option<Guild>) {
        println!(
            "info: a guild has become unavailable (id = {}, name = {:?})",
            incomplete.id,
            full.map(|guild| guild.name)
        );
    }
}

#[tokio::main]
async fn main() {
    let version = get_version_string();
    println!("{version}");

    dotenvy::dotenv().unwrap();

    let sentry = env::var("SENTRY_DSN").ok().map(|sentry_dsn| {
        sentry::init((
            sentry_dsn,
            sentry::ClientOptions {
                release: sentry::release_name!(),
                ..Default::default()
            },
        ))
    });

    println!(
        "Sentry error reporting {} enabled",
        if sentry.as_ref().map(|s| s.is_enabled()).unwrap_or(false) {
            "IS"
        } else {
            "IS NOT"
        }
    );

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

    let handler = Handler::new(db_pool).await;
    let bot = handler.bot.clone();
    let mut client = Client::builder(token, GatewayIntents::GUILDS)
        .event_handler(handler)
        .await
        .expect("Error creating client");

    {
        let shard_manager = client.shard_manager.clone();

        tokio::spawn(async move {
            tokio::signal::ctrl_c()
                .await
                .expect("failed to listen for ctrl c");
            {
                let services = bot.services.read().await;

                for (name, service) in services.all.iter() {
                    let mut service = service.write().await;

                    match service.stop() {
                        Ok(_) => println!("stopped {name} service"),
                        Err(err) => eprintln!("failed to stop {name} service: {err}"),
                    };
                }

                println!("disconnecting");
                shard_manager.lock().await.shutdown_all().await;
            }
        });
    }

    // Finally, start a single shard, and start listening to events.
    //
    // Shards will automatically attempt to reconnect, and will perform
    // exponential backoff until it reconnects.
    if let Err(why) = client.start().await {
        println!("Client error: {why:?}");
        sentry::capture_error(&why);
    }
}
