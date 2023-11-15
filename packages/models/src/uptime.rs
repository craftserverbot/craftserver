use sqlx::{query, PgPool};

/// Data about the uptime of a Minecraft server in the past week.
#[derive(Debug, Clone)]
pub struct UptimeData {
    samples: u64,
    online_samples: u64,
}

impl UptimeData {
    /// Log uptime data for a server so that it can be retrieved later on. Data expires after 1 week.
    pub async fn update(
        address: (&str, u16),
        is_bedrock: bool,
        is_online: bool,
        db_pool: &PgPool,
    ) -> sqlx::Result<()> {
        query!(
            "INSERT INTO uptime_pings (ip, port, is_bedrock, was_online, expires_after) \
                VALUES ($1, $2, $3, $4, NOW() + INTERVAL '1 WEEK');",
            address.0,
            i32::from(address.1),
            is_bedrock,
            is_online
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
        let row = query!(
            "SELECT COUNT(*) as \"samples!\", COUNT(*) FILTER (WHERE was_online) as \"online_samples!\" \
                FROM uptime_pings \
                WHERE ip = $1 AND port = $2 AND is_bedrock = $3 AND expires_after > NOW();",
            address.0,
            i32::from(address.1),
            is_bedrock
        )
        .fetch_one(db_pool)
        .await?;
        Ok(Self {
            samples: row.samples.try_into().unwrap(),
            online_samples: row.online_samples.try_into().unwrap(),
        })
    }

    /// Remove uptime data that is too old. [`UptimeData::for_server`] will not return data that would
    /// be deleted by this method, so this is solely useful for keeping the database clean.
    pub async fn clean_old_data(db_pool: &PgPool) -> sqlx::Result<()> {
        query!("DELETE FROM uptime_pings WHERE expires_after < NOW();")
            .execute(db_pool)
            .await?;
        Ok(())
    }

    /// Returns the number of times the server was pinged this week. Currently `/view` is not logged so
    /// this data only comes from status feeds.
    pub fn samples(&self) -> u64 {
        self.samples
    }

    /// Returns the percentage of pings this week in which the server was online, where 0 is never and 1 is always.
    pub fn uptime_percent(&self) -> f64 {
        self.online_samples as f64 / self.samples as f64
    }
}
