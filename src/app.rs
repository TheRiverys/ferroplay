//! Ventana principal: vídeo de fondo, controles superpuestos, lista y atajos.

use crate::instance::Server;
use crate::titlebar::{self, WindowFrame};
use crate::video::VideoSurface;
use crate::widgets::{
    self, ACCENT, BACKGROUND, HOVER, Icon, LINE, MUTED, PANEL, Seek, Step, TEXT, icon_button,
};
use eframe::egui::{
    self, Align, Align2, Button, Color32, CornerRadius, CursorIcon, FontId, Frame, Key, Layout, Margin,
    Modifiers, Popup, PopupCloseBehavior, Rect, RichText, Sense, Stroke, Ui, UiBuilder, ViewportCommand,
    pos2, vec2,
};
use eframe::egui_glow;
use nitela::NAME;
use nitela::mpv::{Mpv, RenderContext, Value};
use nitela::player::{
    BASE_OPTIONS, MEDIA_EXTENSIONS, Player, SUBTITLE_EXTENSIONS, codec_name, format_time, has_extension,
};
use nitela::store::{Entry, Store, WindowSize};
use nitela::tr::{self, LANGUAGES, decimal};
use nitela::update::{self, Status};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const HIDE_AFTER: f32 = 2.5;
const BAR_HEIGHT: f32 = 92.0;
/// Espera máxima de los avisos del motor durante la reproducción. Así se dibujan junto con el
/// siguiente fotograma, en vez de repintar la ventana varias veces para cada uno.
const EVENT_DELAY: Duration = Duration::from_millis(50);
/// Cuanto antes, pero una sola vez: egui repinta dos veces si la espera es cero.
const ONCE: Duration = Duration::from_nanos(1);
const SAVE_EVERY: Duration = Duration::from_secs(30);
/// Los archivos que llegan seguidos de otras instancias forman parte de la misma selección.
const BURST: Duration = Duration::from_millis(1500);
const MENU_RECENTS: usize = 10;
/// Deja que termine el arranque antes de buscar actualizaciones.
const UPDATE_DELAY: Duration = Duration::from_secs(5);
const SUB_DELAY_STEP: f64 = 0.1;
const AUDIO_DELAY_STEP: f64 = 0.05;
const SPEEDS: &[f64] = &[0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 3.0];

#[derive(Clone, Copy)]
enum Picker {
    Open,
    Append,
    Folder,
    Subtitle,
}

/// Qué diálogo se abrió y las rutas elegidas en él.
type Picked = (Picker, Vec<String>);

pub struct App {
    // El orden importa: `on_exit` libera `surface` antes de que se cierre el motor.
    surface: Arc<Mutex<Option<VideoSurface>>>,
    player: Player,
    /// Hay reproducción en marcha y los avisos del motor pueden esperar a `EVENT_DELAY`.
    steady: Arc<AtomicBool>,
    picked: (Sender<Picked>, Receiver<Picked>),
    picker_open: bool,
    /// Archivos que entregan otras instancias al arrancar.
    delivered: Receiver<Vec<String>>,
    last_delivery: Option<Instant>,
    last_save: Instant,
    show_playlist: bool,
    show_info: bool,
    url: Option<String>,
    dragged: Option<f64>,
    toast: Option<(String, Instant)>,
    window_title: String,
    was_active: Instant,
    subtitle_lift: f32,
    /// Sin valor si esta copia no se instaló con el instalador: entonces no puede actualizarse.
    update: Option<Status>,
    update_news: (Sender<Status>, Receiver<Status>),
    /// La búsqueda la ha pedido el usuario, que espera una respuesta.
    update_asked: bool,
    /// Volver a abrir el programa después de actualizarlo.
    reopen: bool,
    window_frame: Option<WindowFrame>,
}

/// Opción de menú que lo cierra también al activarla con el teclado o un lector de pantalla.
fn menu_item(ui: &mut Ui, button: Button<'_>) -> bool {
    let clicked = ui.add(button).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

fn speed_text(speed: f64) -> String {
    format!("{}×", speed.to_string().replace('.', tr::decimal_separator()))
}

fn seconds_text(value: f64, digits: usize) -> String {
    tr::seconds(decimal(value, digits))
}

fn is_fullscreen(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().fullscreen.unwrap_or(false))
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        args: Vec<String>,
        store: Store,
        server: Option<Server>,
    ) -> Result<Self, String> {
        apply_style(&cc.egui_ctx);

        let mut options = BASE_OPTIONS.to_vec();
        options.extend([
            ("vo", "libmpv"),
            // Mejor escalado y mejor conversión de HDR, a cambio de algo más de tarjeta gráfica.
            ("profile", "high-quality"),
            ("hwdec", "auto-safe"),
            // El fotograma se entrega en cuanto está listo; la sincronización vertical hace el resto.
            ("video-timing-offset", "0"),
        ]);
        let steady = Arc::new(AtomicBool::new(false));
        let (ctx, waits) = (cc.egui_ctx.clone(), Arc::clone(&steady));
        let notify = move || ctx.request_repaint_after(if waits.load(Relaxed) { EVENT_DELAY } else { ONCE });
        let (mpv, events) = Mpv::new(&options, Some(Box::new(notify)))?;

        let gl = cc.gl.clone().ok_or_else(tr::error_opengl)?;
        let loader = cc.get_proc_address.clone().ok_or_else(tr::error_opengl)?;
        let surface = Arc::new(Mutex::new(None));
        let mut player = Player::new(Arc::clone(&mpv), events, store)?;
        let (ctx, slot) = (cc.egui_ctx.clone(), Arc::clone(&surface));
        // Se ejecuta en el hilo de la interfaz, donde el contexto OpenGL está siempre activo.
        player.video_output = Some(Box::new(move || {
            let render = RenderContext::new(mpv, loader, Box::new(move || ctx.request_repaint_after(ONCE)))?;
            *slot.lock().unwrap() = Some(VideoSurface::new(gl, render)?);
            Ok(())
        }));
        let (tx, delivered) = channel();
        if let Some(server) = server {
            let ctx = cc.egui_ctx.clone();
            server.listen(move |files| {
                let _ = tx.send(files);
                ctx.request_repaint();
            });
        }
        let last_delivery = (!args.is_empty()).then(Instant::now);
        if !args.is_empty() {
            player.open(&args, false);
        }
        let settings = &mut player.store.settings;
        if !settings.version.is_empty() && settings.version != update::CURRENT {
            player.notice = Some(tr::update_done(update::CURRENT));
        }
        settings.version = update::CURRENT.into();
        let search = settings.auto_update && update::is_due(settings.update_checked, update::now());
        let mut app = Self {
            surface,
            player,
            steady,
            picked: channel(),
            picker_open: false,
            delivered,
            last_delivery,
            last_save: Instant::now(),
            show_playlist: false,
            show_info: false,
            url: None,
            dragged: None,
            toast: None,
            window_title: String::new(),
            was_active: Instant::now(),
            subtitle_lift: 0.0,
            update: update::installed().then_some(Status::Idle),
            update_news: channel(),
            update_asked: false,
            reopen: false,
            window_frame: WindowFrame::install(cc),
        };
        if search {
            app.search_update(&cc.egui_ctx, UPDATE_DELAY);
        }
        Ok(app)
    }

    /// Busca y descarga la versión nueva en otro hilo.
    fn search_update(&mut self, ctx: &egui::Context, delay: Duration) {
        if !matches!(self.update, Some(Status::Idle | Status::Current | Status::Failed(_))) {
            return;
        }
        self.update = Some(Status::Checking);
        let (tx, ctx) = (self.update_news.0.clone(), ctx.clone());
        std::thread::spawn(move || {
            std::thread::sleep(delay);
            update::run(&update::Source::github(), update::CURRENT, &update::download_dir(), |status| {
                let _ = tx.send(status);
                ctx.request_repaint_after(ONCE);
            });
        });
    }

    fn receive_update(&mut self) {
        while let Ok(status) = self.update_news.1.try_recv() {
            let asked = self.update_asked;
            match &status {
                Status::Current => {
                    self.player.store.settings.update_checked = update::now();
                    if asked {
                        self.say(tr::update_current(update::CURRENT));
                    }
                }
                // Sin interrumpir un vídeo: el aviso sigue en el menú y en la pantalla inicial.
                Status::Ready(new) if asked || self.player.state.idle => {
                    self.say(tr::update_ready(&new.version));
                }
                Status::Failed(e) if asked => self.say(e.as_str()),
                _ => {}
            }
            if matches!(status, Status::Current | Status::Ready(_) | Status::Failed(_)) {
                self.update_asked = false;
            }
            self.update = Some(status);
        }
    }

    fn update_menu(&mut self, ui: &mut Ui) {
        let Some(status) = self.update.clone() else { return };
        ui.separator();
        match status {
            Status::Ready(new) => {
                if menu_item(ui, Button::new(tr::update_restart(&new.version))) {
                    self.restart(ui.ctx());
                }
            }
            Status::Downloading(version, percent) => {
                ui.add_enabled(false, Button::new(tr::update_downloading(tr::percent(percent), version)));
            }
            Status::Checking if self.update_asked => {
                ui.add_enabled(false, Button::new(tr::update_checking()));
            }
            _ => {
                if menu_item(ui, Button::new(tr::update_search(update::CURRENT))) {
                    self.update_asked = true;
                    self.search_update(ui.ctx(), Duration::ZERO);
                }
            }
        }
        let auto = self.player.store.settings.auto_update;
        if menu_item(ui, Button::selectable(auto, tr::update_auto())) {
            self.player.store.settings.auto_update = !auto;
            if !auto {
                self.search_update(ui.ctx(), Duration::ZERO);
            } else if matches!(self.update, Some(Status::Ready(_))) {
                self.update = Some(Status::Idle);
            }
        }
    }

    fn restart(&mut self, ctx: &egui::Context) {
        self.reopen = true;
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    /// Abre el diálogo del sistema en otro hilo para no congelar el vídeo.
    fn pick(&mut self, ctx: &egui::Context, picker: Picker) {
        if self.picker_open {
            return;
        }
        self.picker_open = true;
        let (tx, ctx) = (self.picked.0.clone(), ctx.clone());
        std::thread::spawn(move || {
            let dialog = rfd::FileDialog::new();
            let paths: Option<Vec<PathBuf>> = match picker {
                Picker::Open | Picker::Append => dialog
                    .add_filter(tr::filter_media(), MEDIA_EXTENSIONS)
                    .add_filter(tr::filter_all(), &["*"])
                    .pick_files(),
                Picker::Folder => dialog.pick_folder().map(|p| vec![p]),
                Picker::Subtitle => {
                    dialog.add_filter(tr::filter_subtitles(), SUBTITLE_EXTENSIONS).pick_files()
                }
            };
            let paths = paths.unwrap_or_default().iter().map(|p| path_text(p)).collect();
            let _ = tx.send((picker, paths));
            ctx.request_repaint();
        });
    }

    fn add_subtitles(&mut self, paths: &[String]) {
        for path in paths {
            self.player.add_subtitle(path);
        }
    }

    fn receive_picked(&mut self) {
        while let Ok((picker, paths)) = self.picked.1.try_recv() {
            self.picker_open = false;
            match picker {
                Picker::Open | Picker::Folder => self.player.open(&paths, false),
                Picker::Append => self.player.open(&paths, true),
                Picker::Subtitle => self.add_subtitles(&paths),
            }
        }
    }

    /// Otra instancia se ha abierto: reproduce aquí sus archivos y pone esta ventana delante.
    fn receive_delivered(&mut self, ctx: &egui::Context) {
        while let Ok(files) = self.delivered.try_recv() {
            if !files.is_empty() {
                let append = self.last_delivery.is_some_and(|t| t.elapsed() < BURST);
                self.player.open(&files, append);
                self.last_delivery = Some(Instant::now());
            }
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
    }

    fn receive_dropped(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> =
            ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if dropped.is_empty() {
            return;
        }
        let (subs, media): (Vec<_>, Vec<_>) =
            dropped.into_iter().partition(|p| has_extension(p, SUBTITLE_EXTENSIONS));
        let texts = |v: Vec<PathBuf>| v.iter().map(|p| path_text(p)).collect::<Vec<_>>();
        if !media.is_empty() {
            self.player.open_with_subtitles(&texts(media), texts(subs));
        } else if self.player.state.idle {
            self.say(tr::subtitles_need_video());
        } else {
            self.add_subtitles(&texts(subs));
        }
    }

    fn say(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), Instant::now()));
    }

    fn set_speed(&mut self, speed: f64) {
        self.player.set_speed(speed);
        self.say(tr::speed_is(speed_text(self.player.state.speed)));
    }

    fn change_volume(&mut self, delta: f64) {
        self.player.set_volume(self.player.state.volume + delta);
        self.say(tr::volume_is(tr::percent(self.player.state.volume.round())));
    }

    /// Pasa a la pista siguiente; los subtítulos incluyen el paso «desactivados».
    fn cycle_track(&mut self, kind: &str, property: &str) {
        let tracks: Vec<_> = self.player.state.tracks_of(kind).cloned().collect();
        if tracks.is_empty() {
            return self.say(if kind == "sub" { tr::subtitles_none() } else { tr::audio_none() });
        }
        let next = tracks.iter().position(|t| t.selected).map_or(0, |i| i + 1);
        match tracks.get(next).or(if kind == "audio" { tracks.first() } else { None }) {
            Some(track) => {
                self.player.set_text(property, &track.id.to_string());
                self.say(track.label());
            }
            None => {
                self.player.set_text(property, "no");
                self.say(tr::subtitles_turned_off());
            }
        }
    }

    fn toggle_fullscreen(ctx: &egui::Context) {
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!is_fullscreen(ctx)));
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.text_edit_focused() || self.url.is_some() {
            return;
        }
        let focused = ctx.memory(|m| m.focused().is_some());
        let pressed = |modifiers: Modifiers, key: Key| ctx.input_mut(|i| i.consume_key(modifiers, key));
        let plain = |key| pressed(Modifiers::NONE, key);

        if pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::O) {
            self.pick(ctx, Picker::Folder);
        }
        if pressed(Modifiers::COMMAND, Key::O) || plain(Key::O) {
            self.pick(ctx, Picker::Open);
        }
        if pressed(Modifiers::COMMAND, Key::U) {
            self.url = Some(String::new());
        }
        if plain(Key::F) || plain(Key::F11) {
            Self::toggle_fullscreen(ctx);
        }
        // Si hay un menú abierto, Esc lo cierra a él.
        if is_fullscreen(ctx) && !Popup::is_any_open(ctx) && plain(Key::Escape) {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        }
        if plain(Key::L) {
            self.show_playlist = !self.show_playlist;
        }
        if plain(Key::I) {
            self.show_info = !self.show_info;
        }
        if plain(Key::M) {
            self.player.toggle_mute();
        }
        // Con un control enfocado mediante Tab, espacio y flechas pertenecen a ese control.
        if !focused {
            if plain(Key::ArrowUp) {
                self.change_volume(5.0);
            }
            if plain(Key::ArrowDown) {
                self.change_volume(-5.0);
            }
        }
        if self.player.state.idle {
            return;
        }
        if (!focused && plain(Key::Space)) || plain(Key::K) {
            self.player.toggle_pause();
        }
        if !focused {
            for (modifiers, step) in [(Modifiers::SHIFT, 30.0), (Modifiers::NONE, 5.0)] {
                if pressed(modifiers, Key::ArrowRight) {
                    self.player.seek_by(step);
                }
                if pressed(modifiers, Key::ArrowLeft) {
                    self.player.seek_by(-step);
                }
            }
        }
        if plain(Key::N) {
            self.player.next();
        }
        if plain(Key::P) {
            self.player.previous();
        }
        if plain(Key::A) {
            self.cycle_track("audio", "aid");
        }
        if plain(Key::S) {
            self.cycle_track("sub", "sid");
        }
        for (key, sign) in [(Key::G, -1.0), (Key::H, 1.0)] {
            if pressed(Modifiers::SHIFT, key) {
                self.player.set_audio_delay(self.player.state.audio_delay + sign * AUDIO_DELAY_STEP);
                self.say(tr::audio_delay_is(seconds_text(self.player.state.audio_delay, 2)));
            }
            if plain(key) {
                self.player.set_sub_delay(self.player.state.sub_delay + sign * SUB_DELAY_STEP);
                self.say(tr::subtitles_delay_is(seconds_text(self.player.state.sub_delay, 1)));
            }
        }
        if plain(Key::Plus) || plain(Key::CloseBracket) {
            self.set_speed(self.player.state.speed + 0.25);
        }
        if plain(Key::Minus) || plain(Key::OpenBracket) {
            self.set_speed(self.player.state.speed - 0.25);
        }
        if plain(Key::Period) {
            self.player.command(&["frame-step"]);
        }
        if plain(Key::Comma) {
            self.player.command(&["frame-back-step"]);
        }
        const DIGITS: [Key; 10] = [
            Key::Num0,
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ];
        for (i, key) in DIGITS.into_iter().enumerate() {
            if plain(key) && self.player.state.duration > 0.0 {
                self.player.seek_to(self.player.state.duration * i as f64 / 10.0, true);
            }
        }
    }

    /// Recuerda el tamaño normal de la ventana, no el que tiene a pantalla completa.
    fn track_window(&mut self, ctx: &egui::Context) {
        let (full, maximized, minimized, size) = ctx.input(|i| {
            let v = i.viewport();
            let on = |flag: Option<bool>| flag.unwrap_or(false);
            (on(v.fullscreen), on(v.maximized), on(v.minimized), v.inner_rect.map(|r| r.size()))
        });
        let Some(size) = size.filter(|s| !full && !minimized && s.x > 0.0 && s.y > 0.0) else { return };
        let saved = &mut self.player.store.settings.window;
        // Al maximizar se conserva el tamaño al que volver.
        let normal = saved.filter(|_| maximized).map_or(size, |w| vec2(w.width, w.height));
        *saved = Some(WindowSize { width: normal.x, height: normal.y, maximized });
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let state = &self.player.state;
        let title = if state.idle || state.title.is_empty() {
            NAME.to_owned()
        } else {
            format!("{} – {NAME}", state.title)
        };
        if title != self.window_title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
    }

    /// Los controles se ocultan mientras el vídeo avanza y el ratón está quieto.
    fn controls_visible(&mut self, ctx: &egui::Context) -> bool {
        let state = &self.player.state;
        let playing_video = !state.idle && !state.paused && !state.eof && state.has_video();
        let (moved, down) = ctx.input(|i| {
            let moved = |e: &egui::Event| {
                matches!(e, egui::Event::PointerMoved(_) | egui::Event::PointerButton { .. })
            };
            (i.events.iter().any(moved), i.pointer.any_down())
        });
        let moved = moved || self.window_frame.as_ref().is_some_and(WindowFrame::moved);
        let focused = ctx.memory(|m| m.focused().is_some());
        if !playing_video || moved || down || focused || Popup::is_any_open(ctx) || self.url.is_some() {
            self.was_active = Instant::now();
        }
        let left = HIDE_AFTER - self.was_active.elapsed().as_secs_f32();
        if left > 0.0 {
            ctx.request_repaint_after(Duration::from_secs_f32(left));
        }
        left > 0.0
    }

    /// Sube los subtítulos para que la barra de controles no los tape.
    fn lift_subtitles(&mut self, fraction: f32) {
        if self.subtitle_lift != fraction {
            self.subtitle_lift = fraction;
            self.player.set("sub-pos", Value::Double(f64::from(100.0 * (1.0 - fraction)).round()));
        }
    }

    fn welcome(&mut self, ui: &mut Ui, rect: Rect) {
        const ROW: f32 = 46.0;
        let updatable = matches!(self.update, Some(Status::Ready(_)));
        let head = if updatable { 256.0 } else { 220.0 };
        // Solo los recientes que caben por encima de la barra de controles.
        let free = rect.height() - BAR_HEIGHT - head - 60.0;
        let fits = (free / ROW).clamp(0.0, 5.0) as usize;
        let recent: Vec<Entry> = self.player.store.settings.history.iter().take(fits).cloned().collect();

        let list = if recent.is_empty() { 0.0 } else { 34.0 + ROW * recent.len() as f32 };
        let center = rect.center() - vec2(0.0, BAR_HEIGHT / 2.0);
        let area = Rect::from_center_size(center, vec2(rect.width().min(480.0), head + list));
        ui.scope_builder(UiBuilder::new().max_rect(area).layout(Layout::top_down(Align::Center)), |ui| {
            let (mark, _) = ui.allocate_exact_size(vec2(72.0, 72.0), Sense::hover());
            widgets::paint_logo(ui.painter(), mark);
            ui.add_space(16.0);
            ui.label(RichText::new(tr::drop_hint()).size(19.0).color(TEXT));
            ui.add_space(14.0);
            let open = Button::new(RichText::new(tr::open_file()).size(15.0).color(BACKGROUND).strong())
                .fill(ACCENT)
                .corner_radius(8)
                .min_size(vec2(150.0, 38.0));
            if ui.add(open).clicked() {
                self.pick(ui.ctx(), Picker::Open);
            }
            ui.add_space(6.0);
            ui.label(RichText::new(tr::open_file_shortcut()).color(MUTED));
            if let Some(Status::Ready(new)) = &self.update {
                let text = RichText::new(tr::update_restart(&new.version)).color(ACCENT);
                if ui.button(text).clicked() {
                    self.restart(ui.ctx());
                }
            }
            if recent.is_empty() {
                return;
            }
            ui.add_space(10.0);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(tr::recent()).color(MUTED));
                for entry in &recent {
                    let row = widgets::recent_row(ui, entry, ROW - 2.0);
                    Popup::context_menu(&row).show(|ui| {
                        if ui.button(tr::recent_remove()).clicked() {
                            self.player.store.settings.forget(&entry.path);
                        }
                    });
                    if row.clicked() {
                        self.open_recent(entry);
                    }
                }
            });
        });
    }

    fn open_recent(&mut self, entry: &Entry) {
        if !entry.path.contains("://") && !Path::new(&entry.path).exists() {
            self.say(tr::recent_missing(widgets::entry_title(entry)));
            self.player.store.settings.forget(&entry.path);
            return;
        }
        self.player.open(std::slice::from_ref(&entry.path), false);
    }
    fn audio_cover(&self, ui: &Ui, rect: Rect) {
        let p = ui.painter();
        widgets::paint_icon(p, Icon::Volume, rect.center() - vec2(0.0, 40.0), 3.4, ACCENT);
        let title = self.player.state.title.clone();
        let galley = p.layout(title, FontId::proportional(20.0), TEXT, rect.width() - 60.0);
        let pos = rect.center() + vec2(-galley.size().x / 2.0, 20.0);
        p.galley(pos, galley, TEXT);
    }

    fn info_panel(&self, ui: &Ui, rect: Rect) {
        let s = &self.player.state;
        let mut lines = vec![s.title.clone()];
        if let Some(v) = s.selected("video") {
            lines.push(tr::info_video(format!(
                "{} · {:.0}×{:.0} · {}",
                v.codec.as_deref().map(codec_name).unwrap_or_default(),
                s.width,
                s.height,
                tr::fps(decimal(s.fps, 2))
            )));
            lines.push(match s.hwdec.as_str() {
                "" | "no" => tr::info_software().to_owned(),
                name => tr::info_hardware(name),
            });
            if matches!(s.gamma.as_str(), "pq" | "hlg") {
                lines.push(tr::info_hdr(s.gamma.to_uppercase()));
            }
            lines.push(tr::info_dropped(s.dropped));
        }
        if let Some(a) = s.selected("audio") {
            lines.push(tr::info_audio(format!(
                "{} · {} · {} kHz",
                a.codec.as_deref().map(codec_name).unwrap_or_default(),
                a.channels.as_deref().unwrap_or("?"),
                decimal(a.sample_rate / 1000.0, 1)
            )));
        }
        let p = ui.painter();
        let galley = p.layout(lines.join("\n"), FontId::proportional(14.0), TEXT, rect.width() - 56.0);
        let frame = Rect::from_min_size(rect.min + vec2(16.0, 16.0), galley.size() + vec2(24.0, 20.0));
        p.rect_filled(frame, 8.0, PANEL.gamma_multiply(0.92));
        p.galley(frame.min + vec2(12.0, 10.0), galley, TEXT);
    }

    fn track_list(&mut self, ui: &mut Ui, kind: &str, property: &str) {
        let tracks: Vec<_> = self.player.state.tracks_of(kind).cloned().collect();
        for track in &tracks {
            if ui.selectable_label(track.selected, track.label()).clicked() {
                self.player.set_text(property, &track.id.to_string());
                ui.close();
            }
        }
    }

    fn audio_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(260.0);
        if !self.player.state.idle {
            self.track_list(ui, "audio", "aid");
            let delay = self.player.state.audio_delay;
            let text = seconds_text(delay, 2);
            let hints = [tr::audio_earlier(), tr::audio_later()];
            match widgets::stepper(ui, tr::sync(), &text, hints) {
                Some(Step::By(n)) => self.player.set_audio_delay(delay + n * AUDIO_DELAY_STEP),
                Some(Step::Reset) => self.player.set_audio_delay(0.0),
                None => {}
            }
            ui.separator();
        }
        ui.label(tr::audio_output());
        let devices = self.player.state.audio_devices.clone();
        let chosen = self.player.store.settings.audio_device.clone();
        if ui.selectable_label(chosen.is_none(), tr::audio_output_default()).clicked() {
            self.player.set_audio_device(None);
            ui.close();
        }
        for device in &devices {
            let selected = chosen.as_ref() == Some(&device.name);
            if ui.selectable_label(selected, &device.description).clicked() {
                self.player.set_audio_device(Some(device.name.clone()));
                ui.close();
            }
        }
        if chosen.is_some_and(|c| devices.iter().all(|d| d.name != c)) {
            ui.label(tr::audio_output_missing());
        }
    }

    fn subtitle_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(260.0);
        let none = self.player.state.selected("sub").is_none();
        if ui.selectable_label(none, tr::subtitles_off()).clicked() {
            self.player.set_text("sid", "no");
            ui.close();
        }
        self.track_list(ui, "sub", "sid");
        if ui.button(tr::subtitles_add()).clicked() {
            self.pick(ui.ctx(), Picker::Subtitle);
            ui.close();
        }
        ui.separator();
        let delay = self.player.state.sub_delay;
        let text = seconds_text(delay, 1);
        let hints = [tr::subtitles_earlier(), tr::subtitles_later()];
        match widgets::stepper(ui, tr::sync(), &text, hints) {
            Some(Step::By(n)) => self.player.set_sub_delay(delay + n * SUB_DELAY_STEP),
            Some(Step::Reset) => self.player.set_sub_delay(0.0),
            None => {}
        }
        let scale = self.player.store.settings.sub_scale;
        let text = tr::percent((scale * 100.0).round());
        let hints = [tr::subtitles_smaller(), tr::subtitles_larger()];
        match widgets::stepper(ui, tr::subtitles_size(), &text, hints) {
            Some(Step::By(n)) => self.player.set_sub_scale(scale + n * 0.1),
            Some(Step::Reset) => self.player.set_sub_scale(1.0),
            None => {}
        }
    }

    fn recent_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(260.0);
        ui.set_max_width(420.0);
        let recent: Vec<Entry> =
            self.player.store.settings.history.iter().take(MENU_RECENTS).cloned().collect();
        for entry in &recent {
            if menu_item(ui, Button::new(widgets::entry_title(entry)).truncate()) {
                self.open_recent(entry);
            }
        }
        ui.separator();
        if menu_item(ui, Button::new(tr::history_clear())) {
            self.player.clear_history();
            self.say(tr::history_cleared());
        }
    }

    fn more_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(230.0);
        if menu_item(ui, Button::new(tr::menu_open_file())) {
            self.pick(ui.ctx(), Picker::Open);
        }
        if menu_item(ui, Button::new(tr::menu_open_folder())) {
            self.pick(ui.ctx(), Picker::Folder);
        }
        if menu_item(ui, Button::new(tr::menu_open_url())) {
            self.url = Some(String::new());
        }
        let has_history = !self.player.store.settings.history.is_empty();
        ui.add_enabled_ui(has_history, |ui| {
            ui.menu_button(tr::menu_open_recent(), |ui| self.recent_menu(ui));
        });
        ui.separator();
        let looping = self.player.state.loop_file;
        if menu_item(ui, Button::selectable(looping, tr::menu_repeat())) {
            self.player.set_text("loop-file", if looping { "no" } else { "inf" });
        }
        if menu_item(ui, Button::selectable(self.show_info, tr::menu_info())) {
            self.show_info = !self.show_info;
        }
        if LANGUAGES.len() > 1 {
            ui.menu_button(tr::language(), |ui| self.language_menu(ui));
        }
        self.update_menu(ui);
    }

    fn language_menu(&mut self, ui: &mut Ui) {
        let setting = &mut self.player.store.settings.language;
        let mut chosen = setting.as_deref();
        let auto = std::iter::once((None, tr::language_auto()));
        for (code, name) in auto.chain(LANGUAGES.iter().map(|(code, name)| (Some(*code), *name))) {
            if menu_item(ui, Button::selectable(setting.as_deref() == code, name)) {
                chosen = code;
            }
        }
        if chosen != setting.as_deref() {
            tr::choose(chosen);
            *setting = chosen.map(str::to_owned);
        }
    }

    fn control_bar(&mut self, ui: &mut Ui, rect: Rect, fullscreen: bool) {
        ui.painter().rect_filled(rect, 0.0, PANEL.gamma_multiply(0.94));
        // Evita que los clics sobre el fondo de la barra lleguen al vídeo.
        ui.interact(rect, ui.scope_id().with("bar"), Sense::click_and_drag());
        let inner = rect.shrink2(vec2(18.0, 8.0));
        ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
            match widgets::timeline(ui, &self.player.state, &mut self.dragged) {
                Some(Seek::Preview(t)) => self.player.seek_to(t, false),
                Some(Seek::Commit(t)) => self.player.seek_to(t, true),
                None => {}
            }
            ui.horizontal(|ui| {
                ui.set_height(44.0);
                ui.spacing_mut().item_spacing.x = 6.0;
                self.transport(ui);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.options(ui, fullscreen));
            });
        });
    }

    fn transport(&mut self, ui: &mut Ui) {
        let (idle, paused, eof, muted) = {
            let s = &self.player.state;
            (s.idle, s.paused, s.eof, s.muted)
        };
        let (icon, label) = match (eof, paused || idle) {
            (true, _) => (Icon::Replay, tr::replay()),
            (_, true) => (Icon::Play, tr::play()),
            _ => (Icon::Pause, tr::pause()),
        };
        if icon_button(ui, icon, label, 42.0, false).clicked() {
            if idle {
                self.pick(ui.ctx(), Picker::Open);
            } else {
                self.player.toggle_pause();
            }
        }
        ui.add_enabled_ui(!idle, |ui| {
            if icon_button(ui, Icon::Previous, tr::previous(), 34.0, false).clicked() {
                self.player.previous();
            }
        });
        ui.add_enabled_ui(self.player.has_next(), |ui| {
            if icon_button(ui, Icon::Next, tr::next(), 34.0, false).clicked() {
                self.player.next();
            }
        });
        let (icon, label) = if muted { (Icon::Muted, tr::unmute()) } else { (Icon::Volume, tr::mute()) };
        if icon_button(ui, icon, label, 34.0, false).clicked() {
            self.player.toggle_mute();
        }
        if let Some(volume) = widgets::volume_slider(ui, &self.player.state) {
            self.player.set_volume(volume);
        }
        ui.add_space(8.0);
        let shown = self.dragged.unwrap_or(self.player.state.time);
        let time = format!("{} / {}", format_time(shown), format_time(self.player.state.duration));
        ui.label(RichText::new(time).color(TEXT).size(14.0));
        if self.player.state.buffering {
            ui.spinner();
        }
    }

    /// Botones de la derecha, en orden inverso.
    fn options(&mut self, ui: &mut Ui, fullscreen: bool) {
        let (icon, label) = if fullscreen {
            (Icon::ExitFullscreen, tr::fullscreen_exit())
        } else {
            (Icon::Fullscreen, tr::fullscreen())
        };
        if icon_button(ui, icon, label, 34.0, false).clicked() {
            Self::toggle_fullscreen(ui.ctx());
        }
        let more = icon_button(ui, Icon::More, tr::more_options(), 34.0, false);
        Popup::menu(&more).show(|ui| self.more_menu(ui));
        if icon_button(ui, Icon::Playlist, tr::playlist_toggle(), 34.0, self.show_playlist).clicked() {
            self.show_playlist = !self.show_playlist;
        }
        let speed = ui.button(speed_text(self.player.state.speed)).on_hover_text(tr::speed());
        Popup::menu(&speed).show(|ui| {
            for &s in SPEEDS {
                if ui.selectable_label(self.player.state.speed == s, speed_text(s)).clicked() {
                    self.player.set_speed(s);
                }
            }
        });
        // Se recortan si un idioma los hace demasiado largos. Sus menús siguen abiertos mientras se
        // ajustan los valores.
        let stay = PopupCloseBehavior::CloseOnClickOutside;
        ui.add_enabled_ui(!self.player.state.idle, |ui| {
            let subs = ui.add(Button::new(tr::subtitles()).truncate());
            Popup::menu(&subs).close_behavior(stay).show(|ui| self.subtitle_menu(ui));
        });
        let audio = ui.add(Button::new(tr::audio()).truncate());
        Popup::menu(&audio).close_behavior(stay).show(|ui| self.audio_menu(ui));
    }
    fn playlist_panel(&mut self, ui: &mut Ui) {
        let top = 14 + titlebar::height(is_fullscreen(ui.ctx())) as i8;
        let frame = Frame::new().fill(PANEL).inner_margin(Margin { top, ..Margin::same(14) });
        egui::Panel::right("playlist").frame(frame).default_size(290.0).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr::playlist()).size(16.0).color(TEXT).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, Icon::Close, tr::playlist_close(), 28.0, false).clicked() {
                        self.show_playlist = false;
                    }
                });
            });
            ui.add_space(6.0);
            if ui.button(tr::playlist_add()).clicked() {
                self.pick(ui.ctx(), Picker::Append);
            }
            ui.add_space(6.0);
            if self.player.state.playlist.is_empty() {
                ui.label(RichText::new(tr::playlist_empty()).color(MUTED));
            }
            let items = self.player.state.playlist.clone();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for (i, item) in items.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let width = ui.available_width() - 36.0;
                        let row = Button::selectable(item.current, (item.label(), egui::Atom::grow()))
                            .truncate()
                            .min_size(vec2(width, 30.0));
                        if ui.add_sized(vec2(width, 30.0), row).clicked() {
                            self.player.play_index(i);
                        }
                        if icon_button(ui, Icon::Close, tr::playlist_remove(), 26.0, false).clicked() {
                            self.player.command(&["playlist-remove", &i.to_string()]);
                        }
                    });
                }
            });
        });
    }

    fn url_dialog(&mut self, ctx: &egui::Context) {
        let Some(url) = &mut self.url else { return };
        let mut open = false;
        let mut cancel = false;
        let modal = egui::Modal::new(egui::Id::unique("url")).show(ctx, |ui| {
            ui.set_width(400.0);
            ui.label(RichText::new(tr::url_title()).size(17.0).strong().color(TEXT));
            ui.add_space(8.0);
            let edit = egui::TextEdit::singleline(url).hint_text("https://…").desired_width(f32::INFINITY);
            let response = ui.add(edit);
            if !response.has_focus() && !response.lost_focus() {
                response.request_focus();
            }
            open = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                open |= ui.add_enabled(!url.trim().is_empty(), Button::new(tr::url_open())).clicked();
                cancel = ui.button(tr::url_cancel()).clicked();
            });
        });
        if open && !url.trim().is_empty() {
            let target = url.trim().to_owned();
            self.player.open(&[target], false);
            self.url = None;
        } else if cancel || modal.should_close() {
            self.url = None;
        }
    }

    fn paint_toast(&mut self, ui: &Ui, rect: Rect) {
        if let Some(notice) = self.player.notice.take() {
            self.say(notice);
        }
        if let Some(error) = self.player.error.take() {
            self.say(error);
        }
        let Some((text, since)) = &self.toast else { return };
        // Los mensajes largos, como los errores, permanecen más tiempo.
        let duration = Duration::from_secs_f32(1.5 + text.chars().count() as f32 * 0.04);
        let Some(left) = duration.checked_sub(since.elapsed()) else {
            self.toast = None;
            return;
        };
        ui.ctx().request_repaint_after(left);
        let p = ui.painter();
        let galley = p.layout(text.clone(), FontId::proportional(15.0), TEXT, rect.width() - 80.0);
        let size = galley.size() + vec2(28.0, 18.0);
        let frame = Align2::CENTER_TOP.anchor_size(pos2(rect.center().x, rect.top() + 24.0), size);
        p.rect_filled(frame, 8.0, PANEL);
        p.galley(frame.min + vec2(14.0, 9.0), galley, TEXT);
    }

    fn paint_video(&self, ui: &Ui, rect: Rect) {
        let surface = Arc::clone(&self.surface);
        ui.painter().add(egui::PaintCallback {
            rect,
            callback: Arc::new(egui_glow::CallbackFn::new(move |info, painter| {
                if let Some(surface) = surface.lock().unwrap().as_mut() {
                    surface.paint(&info, painter);
                }
            })),
        });
    }

    /// Vídeo y todo lo que se le superpone, salvo la barra de título. Indica si se ven los controles.
    fn video_area(&mut self, ui: &mut Ui) -> bool {
        let rect = ui.max_rect();
        let fullscreen = is_fullscreen(ui.ctx());
        // Lo que no es el vídeo empieza debajo de la barra de título.
        let title_height = titlebar::height(fullscreen);
        let below = rect.with_min_y(rect.top() + title_height);
        let video = ui.interact(rect, ui.scope_id().with("video"), Sense::click());
        if video.double_clicked() {
            Self::toggle_fullscreen(ui.ctx());
        }
        if video.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta().y);
            if scroll != 0.0 {
                self.change_volume(f64::from(scroll) / 10.0);
            }
        }

        let visible = self.controls_visible(ui.ctx());
        self.lift_subtitles(if visible { BAR_HEIGHT / rect.height() } else { 0.0 });
        if self.player.state.idle {
            self.welcome(ui, below);
        } else {
            let state = &self.player.state;
            if state.selected("video").is_none() && !state.tracks.is_empty() {
                // Sin vídeo, la textura conservaría el último fotograma del archivo anterior.
                self.audio_cover(ui, rect);
            } else {
                self.paint_video(ui, rect);
                if visible && title_height > 0.0 {
                    titlebar::paint_shade(ui.painter(), rect);
                }
            }
            if self.show_info {
                self.info_panel(ui, below);
            }
        }
        if ui.input(|i| !i.raw.hovered_files.is_empty()) {
            let inner = rect.shrink(10.0);
            ui.painter().rect_stroke(inner, 12.0, Stroke::new(3.0, ACCENT), egui::StrokeKind::Inside);
        }
        self.paint_toast(ui, below);

        if visible {
            let bar = Rect::from_min_max(pos2(rect.left(), rect.bottom() - BAR_HEIGHT), rect.max);
            self.control_bar(ui, bar, fullscreen);
        } else {
            ui.ctx().set_cursor_icon(CursorIcon::None);
        }
        visible
    }

    fn title_bar(&mut self, ui: &mut Ui, video: Rect, visible: bool) {
        let Some(frame) = &self.window_frame else { return };
        let fullscreen = is_fullscreen(ui.ctx());
        let zones = (visible && !fullscreen).then(|| {
            let state = &self.player.state;
            let title = if state.idle || state.title.is_empty() { NAME } else { &state.title };
            titlebar::show(ui, ui.ctx().content_rect(), title, video.right())
        });
        // Con un menú abierto, pulsar en la barra lo cierra en vez de mover la ventana.
        let covered = Popup::is_any_open(ui.ctx()) || self.url.is_some();
        frame.set(zones.filter(|_| !covered), !fullscreen, ui.ctx().pixels_per_point());
    }
}

impl eframe::App for App {
    /// Se ejecuta también con la ventana minimizada.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.player.update();
        self.receive_picked();
        self.receive_delivered(ctx);
        self.receive_update();
        self.update_title(ctx);

        let s = &self.player.state;
        let playing = !s.idle && !s.paused && !s.eof;
        crate::power::keep_awake(playing, s.has_video());
        // Cerca del final se atiende al momento, para no alargar el paso al siguiente archivo.
        let ending = s.duration > 0.0 && s.duration - s.time < 1.0;
        self.steady.store(playing && s.time > 0.0 && !ending, Relaxed);
        if playing && self.last_save.elapsed() > SAVE_EVERY {
            self.last_save = Instant::now();
            self.player.save();
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.track_window(&ctx);
        self.receive_dropped(&ctx);
        self.shortcuts(&ctx);
        if self.show_playlist {
            self.playlist_panel(ui);
        }
        let video = egui::CentralPanel::default()
            .frame(Frame::new().fill(BACKGROUND))
            .show(ui, |ui| (ui.max_rect(), self.video_area(ui)));
        let (rect, visible) = video.inner;
        self.title_bar(ui, rect, visible);
        self.url_dialog(&ctx);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        BACKGROUND.to_normalized_gamma_f32()
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.player.update();
        self.player.save();
        // La salida de vídeo debe liberarse con el contexto OpenGL todavía activo.
        self.surface.lock().unwrap().take();
        crate::power::keep_awake(false, false);
        if let Some(Status::Ready(new)) = &self.update
            && let Err(e) = update::install(new, self.reopen)
        {
            eprintln!("No se pudo abrir el instalador de la actualización: {e}");
        }
    }
}

fn apply_style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.menu_corner_radius = CornerRadius::same(8);
        v.window_corner_radius = CornerRadius::same(12);
        v.extreme_bg_color = BACKGROUND;
        v.selection.bg_fill = ACCENT.gamma_multiply(0.35);
        v.selection.stroke = Stroke::new(1.0, TEXT);
        let w = &mut v.widgets;
        for (visuals, fill, text) in [
            (&mut w.noninteractive, PANEL, MUTED),
            (&mut w.inactive, Color32::TRANSPARENT, TEXT),
            (&mut w.hovered, HOVER, TEXT),
            (&mut w.active, LINE, TEXT),
            (&mut w.open, HOVER, TEXT),
        ] {
            visuals.bg_fill = fill;
            visuals.weak_bg_fill = fill;
            visuals.fg_stroke = Stroke::new(1.0, text);
            visuals.bg_stroke = Stroke::NONE;
            visuals.corner_radius = CornerRadius::same(6);
            visuals.expansion = 0.0;
        }
        w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        style.spacing.button_padding = vec2(10.0, 6.0);
        style.spacing.interact_size.y = 30.0;
        for font in style.text_styles.values_mut() {
            font.size = font.size.max(14.0);
        }
        style.interaction.selectable_labels = false;
    });
}

/// Convierte los argumentos relativos en rutas absolutas y deja intactas las direcciones de red.
pub fn resolve_argument(arg: String) -> String {
    if arg.contains("://") {
        return arg;
    }
    std::path::absolute(&arg).map_or(arg, |p| path_text(&p))
}
