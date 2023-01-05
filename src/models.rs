#[derive(Debug)]
pub struct UpdateFeed {
    pub feed_id: i32,
    pub ip: String,
    pub port: i32,
    pub channel_id: i64,
    pub guild_id: i64,
}
