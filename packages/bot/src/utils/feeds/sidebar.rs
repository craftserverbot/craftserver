use craftserver_models::feeds::sidebar::SidebarFeedComponent;

use super::embed::FeedEmbed;
use crate::utils::{feeds::embed::FeedEmbedVariant, string::Utf8Truncate};

pub trait SidebarFeedComponentExt {
    #[must_use]
    fn display(&self, embed: &FeedEmbed) -> String;
}

impl SidebarFeedComponentExt for SidebarFeedComponent {
    fn display(&self, embed: &FeedEmbed) -> String {
        let (data, duration) = match &embed.variant {
            FeedEmbedVariant::Ok(data, duration) => (data, duration),
            FeedEmbedVariant::ParseErr(_) => {
                return "Server unavailable".to_string();
            }
            FeedEmbedVariant::Err => {
                return "Server offline".to_string();
            }
        };

        let prefix = match self {
            SidebarFeedComponent::PlayerCount | SidebarFeedComponent::PlayerCountAndLimit => {
                "Players: "
            }
            SidebarFeedComponent::PingLatency => "Ping: ",
            _ => "",
        };

        const UNKNOWN: &str = "Unknown";

        let data = match self {
            SidebarFeedComponent::PlayerCount => data
                .players
                .as_ref()
                .map(|players| players.online.to_string())
                .unwrap_or_else(|| UNKNOWN.to_string()),
            SidebarFeedComponent::PlayerCountAndLimit => data
                .players
                .as_ref()
                .map(|players| format!("{}/{}", players.online, players.max))
                .unwrap_or_else(|| UNKNOWN.to_string()),
            SidebarFeedComponent::PingLatency => format!("{}ms", duration.as_millis()),
            SidebarFeedComponent::IsOnline => "Server online".to_string(),
        };

        let mut display_string = format!("{}{}", prefix, data);
        display_string.utf8_truncate(100);
        display_string
    }
}
