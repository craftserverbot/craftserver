use std::collections::HashSet;

use async_trait::async_trait;

pub mod api;
pub mod feeds;
pub mod guild;
pub mod history;

#[async_trait]
pub trait GuildItemModel: IdModel {
    /// Get all of the items that are attached to a certain guild.
    #[must_use]
    async fn all_in_guild(guild_id: i64, db_pool: &Self::DbPool) -> sqlx::Result<Vec<Self>>
    where
        Self: Sized;
    /// Get all of the ids of the items that are attached to a certain guild.
    #[must_use]
    async fn all_ids_in_guild(guild_id: i64, db_pool: &Self::DbPool) -> sqlx::Result<Vec<i32>>;
    /// Get all unique guild ids that have items attached to them.
    #[must_use]
    async fn all_guilds(db_pool: &Self::DbPool) -> sqlx::Result<HashSet<i64>>;
}

#[async_trait]
pub trait IdModel {
    type DbPool;
    /// Get an item by its id.
    #[must_use]
    async fn get(id: i32, db_pool: &Self::DbPool) -> sqlx::Result<Self>
    where
        Self: Sized;
    /// Delete an item by its id. Requires a guild id to prevent cross-server mess-ups.
    async fn delete_id(id: i32, guild_id: i64, db_pool: &Self::DbPool) -> sqlx::Result<bool>
    where
        Self: Sized;
    /// Delete an item.
    async fn delete(&self, db_pool: &Self::DbPool) -> sqlx::Result<()>;
}
