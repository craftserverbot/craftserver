use craftserver_models::history::HistoricalData;
use skia_safe::{
    gradient_shader::GradientShaderColors, paint::Style, surfaces, Canvas, Color, Data,
    EncodedImageFormat, Font, FontMgr, Paint, Path, Point, Rect, TextBlob, TileMode, HSV,
};

const WIDTH: i32 = 1000;
const HEIGHT: i32 = 500;

/// Returns PNG image data for a card.
pub fn create_card(
    name: &str,
    data: &HistoricalData,
    theme_color: &Color,
) -> Result<Data, Box<dyn std::error::Error>> {
    eprintln!("Creating card for {}: {data:#?}", name);
    let mut surface = surfaces::raster_n32_premul((WIDTH, HEIGHT)).expect("surface");
    surface.canvas().clear(Color::new(0xff212121));

    let mut border = Paint::default();
    border.set_color(Color::new(0xff4dabf7));
    border.set_anti_alias(true);
    border.set_stroke_width(2.0);
    border.set_style(Style::Stroke);
    let mut text = border.clone();
    text.set_style(Style::Fill);
    text.set_color(Color::WHITE);
    let mut bg = text.clone();
    bg.set_color(Color::BLACK);
    let mut baseline = border.clone();
    baseline.set_color(Color::new(0xff999999));
    baseline.set_stroke_width(1.0);
    baseline.set_style(Style::Fill);
    let mut tick_line = baseline.clone();
    tick_line.set_stroke_width(0.5);
    tick_line.set_color(Color::new(0xff383838));

    let font = Font::new(
        FontMgr::new()
            .match_family_style("Red Hat Display", skia_safe::FontStyle::default())
            .unwrap(),
        60.0,
    );

    _ = draw_template(surface.canvas(), &border, &bg, &text, &font, name);
    _ = draw_line_graph(
        surface.canvas(),
        &border,
        &baseline,
        &tick_line,
        &font,
        theme_color,
        data,
    );

    let image_snapshot = surface.image_snapshot();
    let mut context = surface.direct_context();

    let skia_image_data = image_snapshot
        .encode(context.as_mut(), EncodedImageFormat::PNG, None)
        .unwrap();
    Ok(skia_image_data)
}

fn draw_template(
    canvas: &Canvas,
    border: &Paint,
    bg: &Paint,
    text: &Paint,
    font: &Font,
    name: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let inset = 25.0;
    let rect = Rect::new(
        inset,
        inset + 25.0,
        WIDTH as f32 - inset,
        HEIGHT as f32 - inset,
    );
    canvas.draw_round_rect(rect, 50.0, 50.0, bg);
    canvas.draw_round_rect(rect, 50.0, 50.0, border);

    let point = Point::new(inset + 50.0, inset + 25.0);
    canvas.draw_text_blob(TextBlob::new(name, font).unwrap(), point, text);
    Ok(())
}

fn draw_line_graph(
    canvas: &Canvas,
    border: &Paint,
    baseline: &Paint,
    tick_line: &Paint,
    font: &Font,
    theme_color: &Color,
    data: &HistoricalData,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut points = Vec::new();
    const INSET_X: f32 = 75.0;
    const INSET_Y: f32 = 75.0;
    const MAX_WIDTH: f32 = WIDTH as f32 - (INSET_X * 2.0);
    const MAX_HEIGHT: f32 = HEIGHT as f32 - (INSET_Y * 2.0);
    let width_per_point = MAX_WIDTH / data.pings.len().saturating_sub(1) as f32;

    let max_players = data
        .pings
        .iter()
        .map(|ping| ping.players)
        .max()
        .unwrap_or(0);
    let height_per_player = MAX_HEIGHT / max_players as f32;
    // base line
    canvas.draw_line(
        Point::new(INSET_X, INSET_Y + MAX_HEIGHT),
        Point::new(INSET_X + MAX_WIDTH, INSET_Y + MAX_HEIGHT),
        baseline,
    );

    // vertical tick lines
    for (i, ping) in data.pings.iter().enumerate() {
        let x = i as f32 * width_per_point;
        let _y = ping.players as f32 * height_per_player;
        canvas.draw_line(
            Point::new(x + INSET_X, INSET_Y + MAX_HEIGHT),
            Point::new(x + INSET_X, INSET_Y + MAX_HEIGHT - 10.0),
            baseline,
        );
    }
    // use player count to determine horizontal tick height
    let tick_width = (max_players as f64).log10().floor() as i32;
    let tick_width = 10_i32.pow(tick_width as u32);
    // horizontal tick lines and labels to show scale
    for i in (0..=max_players).step_by(tick_width as usize) {
        let y = i as f32 * height_per_player;
        canvas.draw_line(
            Point::new(INSET_X, INSET_Y + MAX_HEIGHT - y),
            Point::new(INSET_X + MAX_WIDTH, INSET_Y + MAX_HEIGHT - y),
            tick_line,
        );
        let mut text_paint = Paint::default();
        text_paint.set_color(Color::DARK_GRAY);
        text_paint.set_anti_alias(true);
        text_paint.set_style(Style::Fill);
        let mut label_font = font.clone();
        label_font.set_size(30.0);
        let text_blob = TextBlob::new(&i.to_string(), &label_font).unwrap();
        canvas.draw_text_blob(
            text_blob,
            Point::new(INSET_X + 5.0, INSET_Y + MAX_HEIGHT - y + 30.0),
            &text_paint,
        );
    }

    let mut line_paint = border.clone();
    line_paint.set_color(*theme_color);
    let gradient_color = theme_color.with_a(100);
    let transparent_gradient_color = theme_color.with_a(0);

    for (i, ping) in data.pings.iter().enumerate() {
        let x = i as f32 * width_per_point;
        let y = ping.players as f32 * height_per_player;
        points.push(Point::new(x + INSET_X, HEIGHT as f32 - (y + INSET_Y)));
    }
    let mut path = Path::new();
    path.move_to(points[0]);
    for point in points {
        path.line_to(point);
        let mut circle = Path::new();
        circle.add_circle(point, 5.0, None);
        canvas.draw_path(&circle, &line_paint);
    }
    canvas.draw_path(&path, &line_paint);

    // gradient shape for fill

    let mut gradient = Paint::default();
    gradient.set_shader(skia_safe::gradient_shader::linear(
        (
            (INSET_X, INSET_Y + MAX_HEIGHT),
            (
                INSET_X,
                INSET_Y + MAX_HEIGHT - (max_players as f32 * height_per_player),
            ),
        ),
        GradientShaderColors::Colors(&[transparent_gradient_color, gradient_color]),
        None,
        TileMode::Clamp,
        None,
        None,
    ));
    gradient.set_anti_alias(true);
    gradient.set_style(Style::Fill);
    // add bottom corners to gradient
    path.line_to(Point::new(INSET_X + MAX_WIDTH, INSET_Y + MAX_HEIGHT));
    path.line_to(Point::new(INSET_X, INSET_Y + MAX_HEIGHT));
    path.close();
    canvas.draw_path(&path, &gradient);
    Ok(())
}

/// pick primary color - red for 0% uptime, green for 100% uptime
pub fn pick_theme_color(data: &HistoricalData) -> Color {
    let uptime = data.online_samples as f32 / data.pings.len() as f32;
    let hsv = HSV {
        h: 120.0 * uptime,
        s: 1.0,
        v: 1.0,
    };
    hsv.to_color(255)
}
