use std::{any::Any, error::Error, sync::Arc};

use async_trait::async_trait;
use craftserver::Named;
use serenity::{model::prelude::GuildId, prelude::Context};
use strum_macros::{Display, EnumString};

pub mod channel_feed;
pub mod edit_feed;
mod feeds;

#[derive(Debug, Clone)]
pub struct ShutdownSignal;

#[async_trait]
pub trait Service: Named + Send + Sync {
    async fn start(&mut self, ctx: &Context) -> Result<(), Box<dyn Error>>;
    async fn stop(&mut self) -> Result<(), Box<dyn Error>>;
}
