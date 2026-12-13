#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod instance;
mod power;
mod titlebar;
mod video;
mod widgets;

use eframe::egui::ViewportBuilder;
use instance::Launch;
use nitela::store::{Store, data_dir};
use nitela::{NAME, tr};

fn main() {
    instance::mark_running();
    let args: Vec<String> = std::env::args().skip(1).map(app::resolve_argument).collect();
    let server = match instance::claim(&args) {
        Launch::Main(server) => server,
        Launch::Delivered => return,
    };
    let store = Store::load(data_dir());
    tr::choose(store.settings.language.as_deref());
    let window = store.settings.window;
    let size = window.map_or([1100.0, 680.0], |w| [w.width, w.height]);
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
        .expect("icono incluido válido");
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title(NAME)
            .with_inner_size(size)
            .with_clamp_size_to_monitor_size(true)
            .with_maximized(window.is_some_and(|w| w.maximized))
            .with_min_inner_size([720.0, 430.0])
            // En Windows la barra de título es propia.
            .with_decorations(!cfg!(windows))
            .with_icon(icon),
        centered: true,
        ..Default::default()
    };
    let result = eframe::run_native(
        NAME,
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc, args, store, server)?))),
    );
    if let Err(e) = result {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title(tr::error_start())
            .set_description(e.to_string())
            .show();
        std::process::exit(1);
    }
}
