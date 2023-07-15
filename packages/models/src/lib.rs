use std::env::{self, VarError};

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use snafu::Snafu;
use sqlx::{query, PgPool};

#[derive(Debug, Deserialize)]
pub struct AccessTokenResponse {
    pub access_token: String,
    pub token_type: String,
    pub expires_in: i64,
    pub refresh_token: String,
    pub scope: String,
}

#[derive(Debug, Snafu)]
pub enum RefreshError {
    #[snafu(context(false))]
    Sqlx { source: sqlx::Error },
    #[snafu(context(false))]
    Reqwest { source: reqwest::Error },
    #[snafu(context(false))]
    EnvVar { source: VarError },
    #[snafu(context(false))]
    Json { source: serde_json::Error },
}

pub struct ApiUser {
    pub token: String,
    pub discord_token: String,
    pub refresh_token: String,
    pub expires_at: DateTime<Utc>,
}

impl ApiUser {
    pub async fn create(
        token: String,
        discord_token: String,
        refresh_token: String,
        expires_in: i64,
        db_pool: &PgPool,
    ) -> sqlx::Result<Self> {
        let expires_at = Utc::now() + Duration::seconds(expires_in);
        query!("insert into api_users (token, discord_token, refresh_token, expires_at) values ($1, $2, $3, $4)", token, discord_token, refresh_token, expires_at)
            .execute(db_pool)
            .await
            .expect("failed to insert connect user");
        Ok(Self {
            token,
            discord_token,
            refresh_token,
            expires_at,
        })
    }

    pub async fn refresh(
        token: String,
        refresh_token: String,
        client_id: String,
        db_pool: &PgPool,
    ) -> Result<String, RefreshError> {
        #[derive(Serialize)]
        struct RefreshQuery {
            client_id: String,
            client_secret: String,
            grant_type: String,
            refresh_token: String,
        }

        let query = RefreshQuery {
            client_id,
            client_secret: env::var("CLIENT_SECRET")?,
            grant_type: "refresh_token".to_string(),
            refresh_token,
        };
        let qs = serde_qs::to_string(&query).unwrap();

        let client = reqwest::Client::new();
        let res = client
            .post("https://discord.com/api/oauth2/token")
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(qs)
            .send()
            .await?;

        let res = res.error_for_status()?;
        let json: AccessTokenResponse = res.json().await?;

        query!(
            "update api_users set discord_token = $1, refresh_token = $2, expires_at = $3 where token = $4",
            json.access_token,
            json.refresh_token,
            Utc::now() + Duration::seconds(json.expires_in),
            token
        )
        .execute(db_pool)
        .await?;

        Ok(json.access_token)
    }
}
