use std::error::Error;

use crate::utils::Named;
use serenity::prelude::Context;

pub mod feeds;
pub mod server_list;

pub trait Service: Named + Send + Sync {
    fn start(&mut self, ctx: &Context) -> Result<(), Box<dyn Error>>;
    fn stop(&mut self) -> Result<(), Box<dyn Error>>;
}
