#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod power;
mod video;
mod widgets;

use eframe::egui::{IconData, ViewportBuilder};

/// Cuadrado redondeado con un triángulo de reproducción, igual que en la pantalla inicial.
fn icon() -> IconData {
    const N: i32 = 64;
    const RADIUS: i32 = 14;
    let mut rgba = Vec::with_capacity((N * N * 4) as usize);
    for y in 0..N {
        for x in 0..N {
            let dx = (RADIUS - x).max(x - (N - 1 - RADIUS)).max(0);
            let dy = (RADIUS - y).max(y - (N - 1 - RADIUS)).max(0);
            let inside = dx * dx + dy * dy <= RADIUS * RADIUS;
            let triangle = (23..=46).contains(&x) && (y - 32).abs() * 23 <= (46 - x) * 15;
            let color = if triangle { widgets::BACKGROUND } else { widgets::ACCENT };
            rgba.extend([color.r(), color.g(), color.b(), if inside { 255 } else { 0 }]);
        }
    }
    IconData { rgba, width: N as u32, height: N as u32 }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).map(app::resolve_argument).collect();
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("FerroPlay")
            .with_inner_size([1100.0, 680.0])
            .with_min_inner_size([720.0, 400.0])
            .with_icon(icon()),
        centered: true,
        ..Default::default()
    };
    let result =
        eframe::run_native("ferroplay", options, Box::new(|cc| Ok(Box::new(app::App::new(cc, args)?))));
    if let Err(e) = result {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("FerroPlay no pudo iniciarse")
            .set_description(e.to_string())
            .show();
        std::process::exit(1);
    }
}
