//! Ventana principal: vídeo de fondo, controles superpuestos, lista y atajos.

use crate::video::VideoSurface;
use crate::widgets::{self, ACCENT, BACKGROUND, HOVER, Icon, LINE, MUTED, PANEL, Seek, TEXT, icon_button};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Key, Layout, Margin, Modifiers,
    Popup, Rect, RichText, Sense, Stroke, Ui, UiBuilder, ViewportCommand, pos2, vec2,
};
use eframe::egui_glow;
use ferroplay::mpv::{Mpv, RenderContext, Value};
use ferroplay::player::{
    BASE_OPTIONS, MEDIA_EXTENSIONS, Player, SUBTITLE_EXTENSIONS, codec_name, format_time, has_extension,
};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const HIDE_AFTER: f32 = 2.5;
const BAR_HEIGHT: f32 = 92.0;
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
    picked: (Sender<Picked>, Receiver<Picked>),
    picker_open: bool,
    show_playlist: bool,
    show_info: bool,
    url: Option<String>,
    dragged: Option<f64>,
    toast: Option<(String, Instant)>,
    window_title: String,
    was_active: Instant,
    subtitle_lift: f32,
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, args: Vec<String>) -> Result<Self, String> {
        apply_style(&cc.egui_ctx);

        let mut options = BASE_OPTIONS.to_vec();
        options.extend([
            ("vo", "libmpv"),
            ("hwdec", "auto-safe"),
            // El fotograma se entrega en cuanto está listo; la sincronización vertical hace el resto.
            ("video-timing-offset", "0"),
        ]);
        let ctx = cc.egui_ctx.clone();
        let (mpv, events) = Mpv::new(&options, Some(Box::new(move || ctx.request_repaint())))?;

        let gl = cc.gl.clone().ok_or("No hay contexto OpenGL.")?;
        let loader = cc.get_proc_address.clone().ok_or("No se puede acceder a las funciones de OpenGL.")?;
        let ctx = cc.egui_ctx.clone();
        let render = RenderContext::new(Arc::clone(&mpv), loader, Box::new(move || ctx.request_repaint()))?;
        let surface = Arc::new(Mutex::new(Some(VideoSurface::new(gl, render)?)));

        let mut player = Player::new(mpv, events)?;
        if !args.is_empty() {
            player.open(&args, false);
        }
        Ok(Self {
            surface,
            player,
            picked: channel(),
            picker_open: false,
            show_playlist: false,
            show_info: false,
            url: None,
            dragged: None,
            toast: None,
            window_title: String::new(),
            was_active: Instant::now(),
            subtitle_lift: 0.0,
        })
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
                    .add_filter("Vídeo y audio", MEDIA_EXTENSIONS)
                    .add_filter("Todos los archivos", &["*"])
                    .pick_files(),
                Picker::Folder => dialog.pick_folder().map(|p| vec![p]),
                Picker::Subtitle => dialog.add_filter("Subtítulos", SUBTITLE_EXTENSIONS).pick_files(),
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

    fn receive_files(&mut self, ctx: &egui::Context) {
        while let Ok((picker, paths)) = self.picked.1.try_recv() {
            self.picker_open = false;
            match picker {
                Picker::Open | Picker::Folder => self.player.open(&paths, false),
                Picker::Append => self.player.open(&paths, true),
                Picker::Subtitle => self.add_subtitles(&paths),
            }
        }
        let dropped: Vec<PathBuf> =
            ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if dropped.is_empty() {
            return;
        }
        let (subs, media): (Vec<_>, Vec<_>) =
            dropped.into_iter().partition(|p| has_extension(p, SUBTITLE_EXTENSIONS));
        let texts = |v: Vec<PathBuf>| v.iter().map(|p| path_text(p)).collect::<Vec<_>>();
        if !media.is_empty() {
            self.player.open(&texts(media), false);
        } else if self.player.state.idle {
            self.say("Abre primero un vídeo y arrastra después los subtítulos.");
        } else {
            self.add_subtitles(&texts(subs));
        }
    }

    fn say(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), Instant::now()));
    }

    fn set_speed(&mut self, speed: f64) {
        self.player.set_speed(speed);
        self.say(format!("Velocidad: {}×", self.player.state.speed));
    }

    fn change_volume(&mut self, delta: f64) {
        self.player.set_volume(self.player.state.volume + delta);
        self.say(format!("Volumen: {:.0} %", self.player.state.volume));
    }

    /// Pasa a la pista siguiente; los subtítulos incluyen el paso «desactivados».
    fn cycle_track(&mut self, kind: &str, property: &str) {
        let tracks: Vec<_> = self.player.state.tracks_of(kind).cloned().collect();
        if tracks.is_empty() {
            let what = if kind == "sub" { "subtítulos" } else { "pistas de audio" };
            return self.say(format!("Este archivo no tiene {what}."));
        }
        let next = tracks.iter().position(|t| t.selected).map_or(0, |i| i + 1);
        match tracks.get(next).or(if kind == "audio" { tracks.first() } else { None }) {
            Some(track) => {
                self.player.set_text(property, &track.id.to_string());
                self.say(track.label());
            }
            None => {
                self.player.set_text(property, "no");
                self.say("Subtítulos desactivados");
            }
        }
    }

    fn toggle_fullscreen(ctx: &egui::Context) {
        let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!full));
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
        if plain(Key::Escape) && ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)) {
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

    fn update_title(&mut self, ctx: &egui::Context) {
        let state = &self.player.state;
        let title = if state.idle || state.title.is_empty() {
            "FerroPlay".to_owned()
        } else {
            format!("{} – FerroPlay", state.title)
        };
        if title != self.window_title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
    }

    /// Los controles se ocultan mientras el vídeo avanza y el ratón está quieto.
    fn controls_visible(&mut self, ctx: &egui::Context) -> bool {
        let state = &self.player.state;
        let playing_video = !state.idle && !state.paused && !state.eof && state.selected("video").is_some();
        let (moved, down) = ctx.input(|i| {
            let moved = |e: &egui::Event| {
                matches!(e, egui::Event::PointerMoved(_) | egui::Event::PointerButton { .. })
            };
            (i.events.iter().any(moved), i.pointer.any_down())
        });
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
        let area = Rect::from_center_size(rect.center(), vec2(rect.width().min(420.0), 210.0));
        ui.scope_builder(UiBuilder::new().max_rect(area).layout(Layout::top_down(Align::Center)), |ui| {
            let (mark, _) = ui.allocate_exact_size(vec2(72.0, 72.0), Sense::hover());
            ui.painter().rect_filled(mark, 18.0, ACCENT);
            widgets::paint_icon(ui.painter(), Icon::Play, mark.center(), 1.9, BACKGROUND);
            ui.add_space(16.0);
            ui.label(RichText::new("Arrastra aquí un vídeo o una canción").size(19.0).color(TEXT));
            ui.add_space(14.0);
            let open =
                egui::Button::new(RichText::new("Abrir archivo").size(15.0).color(BACKGROUND).strong())
                    .fill(ACCENT)
                    .corner_radius(8)
                    .min_size(vec2(150.0, 38.0));
            if ui.add(open).clicked() {
                self.pick(ui.ctx(), Picker::Open);
            }
            ui.add_space(6.0);
            ui.label(RichText::new("Ctrl+O").color(MUTED));
        });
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
            lines.push(format!(
                "Vídeo: {} · {:.0}×{:.0} · {:.2} fps",
                v.codec.as_deref().map(codec_name).unwrap_or_default(),
                s.width,
                s.height,
                s.fps
            ));
            let decoder = match s.hwdec.as_str() {
                "" | "no" => "por software".to_owned(),
                name => format!("por hardware ({name})"),
            };
            lines.push(format!("Decodificación: {decoder}"));
            if matches!(s.gamma.as_str(), "pq" | "hlg") {
                lines.push(format!("HDR ({}) convertido a SDR", s.gamma.to_uppercase()));
            }
            lines.push(format!("Fotogramas perdidos: {:.0}", s.dropped));
        }
        if let Some(a) = s.selected("audio") {
            lines.push(format!(
                "Audio: {} · {} · {:.1} kHz",
                a.codec.as_deref().map(codec_name).unwrap_or_default(),
                a.channels.as_deref().unwrap_or("?"),
                a.sample_rate / 1000.0
            ));
        }
        let p = ui.painter();
        let galley = p.layout(lines.join("\n"), FontId::proportional(14.0), TEXT, rect.width() - 56.0);
        let frame = Rect::from_min_size(rect.min + vec2(16.0, 16.0), galley.size() + vec2(24.0, 20.0));
        p.rect_filled(frame, 8.0, PANEL.gamma_multiply(0.92));
        p.galley(frame.min + vec2(12.0, 10.0), galley, TEXT);
    }

    fn track_menu(&mut self, ui: &mut Ui, kind: &str, property: &str) {
        ui.set_min_width(220.0);
        let tracks: Vec<_> = self.player.state.tracks_of(kind).cloned().collect();
        let none = !tracks.iter().any(|t| t.selected);
        if kind == "sub" && ui.selectable_label(none, "Desactivados").clicked() {
            self.player.set_text(property, "no");
        }
        for track in &tracks {
            if ui.selectable_label(track.selected, track.label()).clicked() {
                self.player.set_text(property, &track.id.to_string());
            }
        }
        if kind == "sub" {
            ui.separator();
            if ui.button("Añadir subtítulos…").clicked() {
                self.pick(ui.ctx(), Picker::Subtitle);
            }
        }
    }

    fn more_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(230.0);
        if ui.button("Abrir archivo…").clicked() {
            self.pick(ui.ctx(), Picker::Open);
        }
        if ui.button("Abrir carpeta…").clicked() {
            self.pick(ui.ctx(), Picker::Folder);
        }
        if ui.button("Abrir dirección de red…").clicked() {
            self.url = Some(String::new());
        }
        ui.separator();
        let looping = self.player.state.loop_file;
        if ui.selectable_label(looping, "Repetir este archivo").clicked() {
            self.player.set_text("loop-file", if looping { "no" } else { "inf" });
        }
        if ui.selectable_label(self.show_info, "Información técnica").clicked() {
            self.show_info = !self.show_info;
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
            (true, _) => (Icon::Replay, "Volver a ver (Espacio)"),
            (_, true) => (Icon::Play, "Reproducir (Espacio)"),
            _ => (Icon::Pause, "Pausar (Espacio)"),
        };
        if icon_button(ui, icon, label, 42.0, false).clicked() {
            if idle {
                self.pick(ui.ctx(), Picker::Open);
            } else {
                self.player.toggle_pause();
            }
        }
        ui.add_enabled_ui(!idle, |ui| {
            if icon_button(ui, Icon::Previous, "Anterior (P)", 34.0, false).clicked() {
                self.player.previous();
            }
        });
        ui.add_enabled_ui(self.player.has_next(), |ui| {
            if icon_button(ui, Icon::Next, "Siguiente (N)", 34.0, false).clicked() {
                self.player.next();
            }
        });
        let (icon, label) =
            if muted { (Icon::Muted, "Activar sonido (M)") } else { (Icon::Volume, "Silenciar (M)") };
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
            (Icon::ExitFullscreen, "Salir de pantalla completa (F)")
        } else {
            (Icon::Fullscreen, "Pantalla completa (F)")
        };
        if icon_button(ui, icon, label, 34.0, false).clicked() {
            Self::toggle_fullscreen(ui.ctx());
        }
        let more = icon_button(ui, Icon::More, "Más opciones", 34.0, false);
        Popup::menu(&more).show(|ui| self.more_menu(ui));
        if icon_button(ui, Icon::Playlist, "Lista de reproducción (L)", 34.0, self.show_playlist).clicked() {
            self.show_playlist = !self.show_playlist;
        }
        let speed = ui.button(format!("{}×", self.player.state.speed)).on_hover_text("Velocidad");
        Popup::menu(&speed).show(|ui| {
            for &s in SPEEDS {
                if ui.selectable_label(self.player.state.speed == s, format!("{s}×")).clicked() {
                    self.player.set_speed(s);
                }
            }
        });
        ui.add_enabled_ui(!self.player.state.idle, |ui| {
            let subs = ui.button("Subtítulos");
            Popup::menu(&subs).show(|ui| self.track_menu(ui, "sub", "sid"));
        });
        let has_audio = self.player.state.tracks_of("audio").next().is_some();
        ui.add_enabled_ui(has_audio, |ui| {
            let audio = ui.button("Audio");
            Popup::menu(&audio).show(|ui| self.track_menu(ui, "audio", "aid"));
        });
    }

    fn playlist_panel(&mut self, ui: &mut Ui) {
        let frame = Frame::new().fill(PANEL).inner_margin(Margin::same(14));
        egui::Panel::right("playlist").frame(frame).default_size(290.0).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Lista de reproducción").size(16.0).color(TEXT).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, Icon::Close, "Cerrar lista (L)", 28.0, false).clicked() {
                        self.show_playlist = false;
                    }
                });
            });
            ui.add_space(6.0);
            if ui.button("Añadir archivos…").clicked() {
                self.pick(ui.ctx(), Picker::Append);
            }
            ui.add_space(6.0);
            if self.player.state.playlist.is_empty() {
                ui.label(RichText::new("La lista está vacía.").color(MUTED));
            }
            let items = self.player.state.playlist.clone();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for (i, item) in items.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let width = ui.available_width() - 36.0;
                        let row = egui::Button::selectable(item.current, (item.label(), egui::Atom::grow()))
                            .truncate()
                            .min_size(vec2(width, 30.0));
                        if ui.add_sized(vec2(width, 30.0), row).clicked() {
                            self.player.play_index(i);
                        }
                        if icon_button(ui, Icon::Close, "Quitar de la lista", 26.0, false).clicked() {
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
            ui.label(RichText::new("Abrir dirección de red").size(17.0).strong().color(TEXT));
            ui.add_space(8.0);
            let edit = egui::TextEdit::singleline(url).hint_text("https://…").desired_width(f32::INFINITY);
            let response = ui.add(edit);
            if !response.has_focus() && !response.lost_focus() {
                response.request_focus();
            }
            open = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                open |= ui.add_enabled(!url.trim().is_empty(), egui::Button::new("Abrir")).clicked();
                cancel = ui.button("Cancelar").clicked();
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

    fn video_area(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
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
            self.welcome(ui, rect);
        } else {
            let state = &self.player.state;
            if state.selected("video").is_none() && !state.tracks.is_empty() {
                // Sin vídeo, la textura conservaría el último fotograma del archivo anterior.
                self.audio_cover(ui, rect);
            } else {
                self.paint_video(ui, rect);
            }
            if self.show_info {
                self.info_panel(ui, rect);
            }
        }
        if ui.input(|i| !i.raw.hovered_files.is_empty()) {
            let inner = rect.shrink(10.0);
            ui.painter().rect_stroke(inner, 12.0, Stroke::new(3.0, ACCENT), egui::StrokeKind::Inside);
        }
        self.paint_toast(ui, rect);

        if visible {
            let bar = Rect::from_min_max(pos2(rect.left(), rect.bottom() - BAR_HEIGHT), rect.max);
            let fullscreen = ui.input(|i| i.viewport().fullscreen.unwrap_or(false));
            self.control_bar(ui, bar, fullscreen);
        } else {
            ui.ctx().set_cursor_icon(CursorIcon::None);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.player.update();
        self.receive_files(&ctx);
        self.shortcuts(&ctx);
        self.update_title(&ctx);

        let s = &self.player.state;
        crate::power::keep_awake(!s.idle && !s.paused && !s.eof, s.selected("video").is_some());

        if self.show_playlist {
            self.playlist_panel(ui);
        }
        egui::CentralPanel::default().frame(Frame::new().fill(BACKGROUND)).show(ui, |ui| self.video_area(ui));
        self.url_dialog(&ctx);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        BACKGROUND.to_normalized_gamma_f32()
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // La salida de vídeo debe liberarse con el contexto OpenGL todavía activo.
        self.surface.lock().unwrap().take();
        crate::power::keep_awake(false, false);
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
