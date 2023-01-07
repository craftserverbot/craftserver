use std::{any::Any, error::Error, sync::Arc};

use async_trait::async_trait;
use craftserver::Named;
use serenity::prelude::Context;

use crate::Bot;

pub mod channel_feed;

#[async_trait]
pub trait Service: Named + Send + Sync {
    async fn start(&mut self, ctx: &Context) -> Result<(), Box<dyn Error>>;
    async fn stop(&mut self) -> Result<(), Box<dyn Error>>;
}
