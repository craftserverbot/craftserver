use std::error::Error;

use async_trait::async_trait;
use craftserver::Named;
use serenity::prelude::Context;

pub mod feeds;

#[derive(Debug, Clone)]
pub struct ShutdownSignal;

#[async_trait]
pub trait Service: Named + Send + Sync {
    async fn start(&mut self, ctx: &Context) -> Result<(), Box<dyn Error>>;
    async fn stop(&mut self) -> Result<(), Box<dyn Error>>;
}
