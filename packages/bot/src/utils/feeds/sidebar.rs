use std::time::Duration;

use craftserver_models::feeds::sidebar::SidebarFeedComponent;
use elytra_ping::ServerPingInfo;

use crate::utils::string::Utf8Truncate;

pub trait SidebarFeedComponentExt {
    fn display(&self, ping_info: Option<&(ServerPingInfo, Duration)>) -> String;
}

impl SidebarFeedComponentExt for SidebarFeedComponent {
    fn display(&self, ping_info: Option<&(ServerPingInfo, Duration)>) -> String {
        let prefix = match self {
            SidebarFeedComponent::PlayerCount | SidebarFeedComponent::PlayerCountAndLimit => {
                "Players: "
            }
            SidebarFeedComponent::PingLatency => "Ping: ",
            _ => "",
        };

        const UNKNOWN: &str = "Unknown";

        let data = match self {
            SidebarFeedComponent::PlayerCount => ping_info
                .and_then(|info| info.0.players.as_ref())
                .map(|players| players.online.to_string())
                .unwrap_or_else(|| UNKNOWN.to_string()),
            SidebarFeedComponent::PlayerCountAndLimit => ping_info
                .and_then(|info| info.0.players.as_ref())
                .map(|players| format!("{}/{}", players.online, players.max))
                .unwrap_or_else(|| UNKNOWN.to_string()),
            SidebarFeedComponent::PingLatency => ping_info
                .map(|info| info.1.as_millis().to_string())
                .unwrap_or_else(|| UNKNOWN.to_string()),
            SidebarFeedComponent::IsOnline => {
                if ping_info.is_some() {
                    "Online".to_string()
                } else {
                    "Offline".to_string()
                }
            }
        };

        let mut display_string = format!("{}{}", prefix, data);
        display_string.utf8_truncate(100);
        display_string
    }
}
