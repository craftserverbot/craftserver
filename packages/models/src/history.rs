use std::sync::Arc;

use chrono::{DateTime, Utc};
use sqlx::{query, PgPool};

pub struct ServerPing {
    pub is_online: bool,
    pub players_online: u32,
}

#[derive(Debug, Clone)]
pub struct HistoricalPing {
    pub players: u32,
    pub at: DateTime<Utc>,
}

/// Data about the uptime of a Minecraft server in the past week.
#[derive(Debug, Clone)]
pub struct HistoricalData {
    /// The number of times the server was pinged this week and was also online.
    pub online_samples: u64,
    /// Previous pings this week. Older pings are first.
    pub pings: Arc<Vec<HistoricalPing>>,
}

impl HistoricalData {
    /// Log uptime data for a server so that it can be retrieved later on.
    pub async fn update(
        address: (&str, u16),
        is_bedrock: bool,
        data: ServerPing,
        db_pool: &PgPool,
    ) -> sqlx::Result<()> {
        query!(
            "INSERT INTO historical_server_data (ip, port, is_bedrock, was_online, players_online, ping_time) \
                VALUES ($1, $2, $3, $4, $5, NOW());",
            address.0,
            i32::from(address.1),
            is_bedrock,
            data.is_online,
            data.players_online as i32,
        )
        .execute(db_pool)
        .await?;
        Ok(())
    }

    /// Retrieve uptime data for a server.
    pub async fn for_server(
        address: (&str, u16),
        is_bedrock: bool,
        db_pool: &PgPool,
    ) -> sqlx::Result<Self> {
        let pings = query!(
            "SELECT players_online, ping_time FROM historical_server_data \
                WHERE ip = $1 AND port = $2 AND is_bedrock = $3 \
                ORDER BY ping_time;",
            address.0,
            i32::from(address.1),
            is_bedrock
        )
        .fetch_all(db_pool);
        let extra_data = query!(
            "SELECT COUNT(*) FILTER (WHERE was_online) as \"online_samples!\" \
                FROM historical_server_data \
                WHERE ip = $1 AND port = $2 AND is_bedrock = $3;",
            address.0,
            i32::from(address.1),
            is_bedrock
        )
        .fetch_one(db_pool);
        let (pings, extra_data) = tokio::try_join!(pings, extra_data)?;
        Ok(Self {
            online_samples: extra_data.online_samples.try_into().unwrap(),
            pings: Arc::new(
                pings
                    .into_iter()
                    .map(|row| HistoricalPing {
                        players: row.players_online as u32,
                        at: row.ping_time,
                    })
                    .collect(),
            ),
        })
    }

    /// Remove uptime data that is older than a week.
    pub async fn clean_old_data(db_pool: &PgPool) -> sqlx::Result<()> {
        query!("DELETE FROM historical_server_data WHERE ping_time < NOW() - INTERVAL '1 week';")
            .execute(db_pool)
            .await?;
        Ok(())
    }

    /// Returns the number of times the server was pinged this week. Currently `/view` is not logged so
    /// this data only comes from status feeds.
    #[inline]
    pub fn samples(&self) -> usize {
        self.pings.len()
    }

    /// Returns the percentage of pings this week in which the server was online, where 0 is never and 1 is always.
    pub fn uptime_percent(&self) -> f64 {
        self.online_samples as f64 / self.samples() as f64
    }
}
