pub mod commands;
pub mod services;

use std::{
    collections::{BTreeMap, HashMap},
    env,
    panic::{catch_unwind, AssertUnwindSafe},
    sync::Arc,
};

use commands::{botinfo::BotInfoCommand, feed::FeedCommand, view::ViewCommand, CommandInfo};
use craftserver::{
    configure_sentry_command_info, create_command_options, create_command_string,
    get_version_string, map_named, AsI64, BotVersions, BuildProfile, INTERNAL_ERROR,
};
use futures::FutureExt;
use sentry::{
    protocol::{AppContext, Context as SentryContext},
    Hub,
};
use serde_json::to_value;
use serenity::{
    async_trait,
    builder::{CreateApplicationCommands, CreateAutocompleteResponse},
    model::{
        application::{
            command::Command,
            interaction::{Interaction, InteractionResponseType},
        },
        gateway::Ready,
        id::GuildId,
        prelude::{
            interaction::application_command::ApplicationCommandInteraction, Guild,
            UnavailableGuild,
        },
    },
    prelude::*,
};
use services::{feeds::FeedsService, Service};
use sqlx::{postgres::PgPoolOptions, Pool, Postgres};
use tokio::sync::RwLock;

use crate::commands::CommandResponse;

pub type Commands = HashMap<&'static str, Box<dyn CommandInfo + 'static>>;
pub type AllServices = HashMap<&'static str, Box<Arc<RwLock<dyn Service + 'static>>>>;

pub struct Bot {
    pub services: RwLock<Services>,
    pub db_pool: Pool<Postgres>,
    pub commands: RwLock<Commands>,
}

pub struct Services {
    pub all: AllServices,
    pub status_feed: Arc<RwLock<FeedsService>>,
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
        let all_services: Vec<Box<Arc<RwLock<dyn Service>>>> =
            vec![Box::new(services.status_feed.clone())];
        let all_services = map_named(all_services);
        services.all = all_services;
    }

    pub async fn new(db_pool: Pool<Postgres>) -> Self {
        let mut services = Services {
            all: HashMap::new(),
            status_feed: Arc::new(RwLock::new(FeedsService::new(db_pool.clone()))),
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
                println!("Received command interaction: /{}", interaction.data.name);

                let bot = Arc::clone(&self.bot);

                tokio::spawn(async move {
                    let _scope = configure_sentry_command_info(
                        &interaction.data,
                        &interaction.user,
                        interaction.guild_id,
                    );

                    async fn get_response<'a>(
                        commands: &'a Commands,
                        ctx: &Context,
                        interaction: &'a ApplicationCommandInteraction,
                    ) -> Option<CommandResponse<'a>> {
                        let Some(command_info) = commands.get(interaction.data.name.as_str()) else {
                            return Some(CommandResponse::Message(Box::new(|message| message.content("not implemented :(".to_string()))));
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
                                message.content(INTERNAL_ERROR.to_string())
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
                            println!("Cannot respond to slash command: {}", why);
                        }
                    }
                });
            }
            Interaction::Autocomplete(interaction) => {
                println!("Autocompleting /{}", interaction.data.name);

                let bot = Arc::clone(&self.bot);

                tokio::spawn(async move {
                    let _scope = configure_sentry_command_info(
                        &interaction.data,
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
                                        "failed to respond to autocomplete: {}, data: {:?}",
                                        err, response
                                    )
                                });
                        }
                    }
                });
            }
            _ => {}
        }
    }

    async fn ready(&self, ctx: Context, ready: Ready) {
        println!("{} is connected!", ready.user.name);

        // publish commands
        {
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

            let command_info_handle = self.bot.commands.read().await;

            let guild_id = env::var("GUILD_ID");
            if BuildProfile::get() == BuildProfile::Developer {
                let guild_id = guild_id.expect("GUILD_ID must be set in developer mode");
                let guild_id = GuildId(guild_id.parse().expect("GUILD_ID must be an integer"));

                println!("note: deleting all global-level commands");
                Command::set_global_application_commands(&ctx.http, |commands_builder| {
                    commands_builder
                })
                .await
                .unwrap();

                let commands = guild_id
                    .set_application_commands(&ctx.http, |commands_builder| {
                        register_commands(&command_info_handle, commands_builder)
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
                        register_commands(&command_info_handle, commands_builder)
                    })
                    .await
                    .unwrap();

                println!("Published {} global application commands", commands.len());

                if let Ok(guild_id) = guild_id {
                    println!("note: deleting all server-level commands from GUILD_ID={guild_id}");

                    let guild_id = GuildId(guild_id.parse().expect("GUILD_ID must be an integer"));

                    guild_id
                        .set_application_commands(&ctx.http, |builder| builder)
                        .await
                        .unwrap();
                }
            }
        }

        // start services
        {
            let services = self.bot.services.read().await;

            for (name, service) in services.all.iter() {
                let mut service = service.write().await;
                match service.start(&ctx).await {
                    Ok(_) => println!("started {name} service"),
                    Err(err) => eprintln!("failed to start {name} service: {err}"),
                };
            }
        }
    }

    async fn guild_create(&self, ctx: Context, guild: Guild, is_new: bool) {
        if is_new {
            println!("info: joined guild {} (id = {})", guild.name, guild.id);
        }
        let services = self.bot.services.read().await;
        let mut status_feeds = services.status_feed.write().await;
        status_feeds
            .spawn_guild_worker(ctx.http, guild.id.0.to_i64())
            .await;
    }

    async fn guild_delete(
        &self,
        _ctx: Context,
        incomplete: UnavailableGuild,
        _full: Option<Guild>,
    ) {
        println!(
            "info: a guild has become unavailable (id = {})",
            incomplete.id
        );
        let services = self.bot.services.read().await;
        let mut status_feeds = services.status_feed.write().await;
        let _result = status_feeds
            .disable_guild_worker(incomplete.id.0.to_i64())
            .await;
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

    #[cfg(not(debug_assertions))]
    if BuildProfile::get() == BuildProfile::Developer && !env::var("FORCE_DEV_BUILD").is_ok() {
        panic!("fatal: this developer build in release mode is likely a mistake. run with the FORCE_DEV_BUILD environment variable to override.");
    }

    #[cfg(not(debug_assertions))]
    if BuildProfile::get() == BuildProfile::Developer && !env::var("FORCE_DEV_BUILD").is_ok() {
        panic!("fatal: this official build in debug mode is likely a mistake. run with the FORCE_OFFICIAL_BUILD environment variable to override.");
    }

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

                    match service.stop().await {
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
        println!("Client error: {:?}", why);
        sentry::capture_error(&why);
    }
}
