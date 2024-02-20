use std::sync::Arc;

use chrono::{Duration, Utc};
use craftserver_card::{create_card, pick_theme_color};
use craftserver_models::history::{HistoricalData, HistoricalPing};
use image::{codecs::png::PngDecoder, DynamicImage};
use show_image::{create_window, WindowOptions};

const WIDTH: i32 = 1000;
const HEIGHT: i32 = 500;

#[show_image::main]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().collect::<Vec<_>>();
    let online_samples = args
        .get(1)
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(10);
    let example_data = HistoricalData {
        online_samples,
        pings: Arc::new(vec![
            HistoricalPing {
                players: 35337,
                at: Utc::now() - Duration::hours(1),
            },
            HistoricalPing {
                players: 35325,
                at: Utc::now() - Duration::hours(2),
            },
            HistoricalPing {
                players: 35345,
                at: Utc::now() - Duration::hours(3),
            },
            HistoricalPing {
                players: 35317,
                at: Utc::now() - Duration::hours(4),
            },
            HistoricalPing {
                players: 35346,
                at: Utc::now() - Duration::hours(5),
            },
            HistoricalPing {
                players: 35310,
                at: Utc::now() - Duration::hours(6),
            },
            HistoricalPing {
                players: 35267,
                at: Utc::now() - Duration::hours(7),
            },
            HistoricalPing {
                players: 35152,
                at: Utc::now() - Duration::hours(8),
            },
            HistoricalPing {
                players: 35098,
                at: Utc::now() - Duration::hours(9),
            },
            HistoricalPing {
                players: 35096,
                at: Utc::now() - Duration::hours(10),
            },
        ]),
    };
    let image_data = create_card("Hypixel", &example_data, &pick_theme_color(&example_data))?;
    let image = DynamicImage::from_decoder(PngDecoder::new(image_data.as_bytes())?)?;

    // Create a window with default options and display the image.
    let opts = WindowOptions {
        size: Some([WIDTH as u32, HEIGHT as u32]),
        ..Default::default()
    };
    let window = create_window("image", opts)?;
    window.set_image("card", image)?;
    window.wait_until_destroyed()?;
    Ok(())
}
