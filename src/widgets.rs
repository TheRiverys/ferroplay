//! Controles propios: iconos vectoriales, botones, barra de volumen y línea de tiempo.

use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use nitela::player::{Chapter, MAX_VOLUME, State, format_time};
use nitela::store::Entry;
use nitela::tr;
use std::f32::consts::TAU;

pub const BACKGROUND: Color32 = Color32::from_rgb(12, 20, 22);
pub const PANEL: Color32 = Color32::from_rgb(20, 32, 35);
pub const HOVER: Color32 = Color32::from_rgb(36, 54, 58);
pub const LINE: Color32 = Color32::from_rgb(48, 69, 74);
const CACHED: Color32 = Color32::from_rgb(86, 112, 117);
pub const TEXT: Color32 = Color32::from_rgb(232, 240, 239);
pub const MUTED: Color32 = Color32::from_rgb(151, 171, 173);
pub const ACCENT: Color32 = Color32::from_rgb(94, 214, 195);

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Play,
    Pause,
    Replay,
    Previous,
    Next,
    Volume,
    Muted,
    Playlist,
    More,
    Fullscreen,
    ExitFullscreen,
    Close,
}

/// Dibuja el logotipo, con las mismas medidas que `scripts/make-icon.ps1`.
pub fn paint_logo(p: &Painter, rect: Rect) {
    const WHITE: Color32 = Color32::from_rgb(242, 251, 249);
    const LIGHT: Color32 = Color32::from_rgb(127, 230, 210);
    // El cuadro ocupa de 8 a 248.
    let scale = rect.width() / 240.0;
    p.rect_filled(rect, 60.0 * scale, Color32::from_rgb(14, 106, 117));
    // Figura que pasa a una distancia `radius` de los puntos, dados en el sentido de las agujas del reloj.
    let rounded = |points: &[Pos2], radius: f32, color: Color32| {
        let n = points.len();
        let outline = (0..n).flat_map(|i| {
            let arrives = (points[i] - points[(i + n - 1) % n]).angle();
            let turn = ((points[(i + 1) % n] - points[i]).angle() - arrives).rem_euclid(TAU);
            (0..=8).map(move |step| {
                let a = arrives - TAU / 4.0 + turn * step as f32 / 8.0;
                rect.min + (points[i] + radius * Vec2::angled(a) - pos2(8.0, 8.0)) * scale
            })
        });
        p.add(Shape::convex_polygon(outline.collect(), color, Stroke::NONE));
    };
    rounded(&[pos2(62.0, 74.0), pos2(142.0, 128.0), pos2(62.0, 182.0)], 10.0, WHITE);
    rounded(&[pos2(168.0, 84.0), pos2(192.0, 64.0)], 8.0, LIGHT);
    rounded(&[pos2(180.0, 128.0), pos2(210.0, 128.0)], 8.0, LIGHT);
    rounded(&[pos2(168.0, 172.0), pos2(192.0, 192.0)], 8.0, LIGHT);
}

/// Dibuja un icono en una cuadrícula de 20×20 centrada en `center`.
pub fn paint_icon(p: &Painter, icon: Icon, center: Pos2, scale: f32, color: Color32) {
    let at = |x: f32, y: f32| center + vec2(x - 10.0, y - 10.0) * scale;
    let stroke = Stroke::new(1.8 * scale, color);
    let fill = |points: Vec<Pos2>| p.add(Shape::convex_polygon(points, color, Stroke::NONE));
    let line = |points: Vec<Pos2>| p.add(Shape::line(points, stroke));
    let bar = |x0, y0, x1, y1| p.rect_filled(Rect::from_min_max(at(x0, y0), at(x1, y1)), scale, color);
    let arc = |cx: f32, cy: f32, r: f32, from: f32, to: f32| -> Vec<Pos2> {
        (0..=16)
            .map(|i| {
                let a = (from + (to - from) * i as f32 / 16.0).to_radians();
                at(cx + r * a.cos(), cy + r * a.sin())
            })
            .collect()
    };
    match icon {
        Icon::Play => {
            fill(vec![at(5.5, 3.0), at(17.0, 10.0), at(5.5, 17.0)]);
        }
        Icon::Pause => {
            bar(4.5, 3.0, 8.5, 17.0);
            bar(11.5, 3.0, 15.5, 17.0);
        }
        Icon::Replay => {
            line(arc(10.0, 10.5, 6.5, -60.0, 220.0));
            fill(vec![at(9.0, 4.9), at(15.2, 1.6), at(15.4, 8.2)]);
        }
        Icon::Previous => {
            bar(4.0, 4.0, 6.0, 16.0);
            fill(vec![at(16.0, 4.0), at(16.0, 16.0), at(7.0, 10.0)]);
        }
        Icon::Next => {
            bar(14.0, 4.0, 16.0, 16.0);
            fill(vec![at(4.0, 4.0), at(13.0, 10.0), at(4.0, 16.0)]);
        }
        Icon::Volume | Icon::Muted => {
            bar(2.0, 7.0, 6.0, 13.0);
            fill(vec![at(4.5, 7.8), at(10.0, 3.0), at(10.0, 17.0), at(4.5, 12.2)]);
            if icon == Icon::Volume {
                line(arc(10.5, 10.0, 3.2, -50.0, 50.0));
                line(arc(10.5, 10.0, 6.6, -50.0, 50.0));
            } else {
                line(vec![at(13.0, 7.5), at(18.0, 12.5)]);
                line(vec![at(18.0, 7.5), at(13.0, 12.5)]);
            }
        }
        Icon::Playlist => {
            for y in [4.5, 10.0, 15.5] {
                bar(2.5, y - 1.0, 4.5, y + 1.0);
                bar(7.0, y - 0.9, 17.5, y + 0.9);
            }
        }
        Icon::More => {
            for x in [4.0, 10.0, 16.0] {
                p.circle_filled(at(x, 10.0), 1.7 * scale, color);
            }
        }
        Icon::Fullscreen | Icon::ExitFullscreen => {
            // Cada esquina apunta hacia fuera o hacia dentro.
            let (corner, end) = if icon == Icon::Fullscreen { (7.0, 2.5) } else { (2.5, 7.0) };
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let pt = |x: f32, y: f32| at(10.0 + sx * x, 10.0 + sy * y);
                line(vec![pt(end, corner), pt(corner, corner), pt(corner, end)]);
            }
        }
        Icon::Close => {
            line(vec![at(5.0, 5.0), at(15.0, 15.0)]);
            line(vec![at(15.0, 5.0), at(5.0, 15.0)]);
        }
    }
}

/// Botón de icono con texto accesible, que también se muestra al pasar el ratón.
pub fn icon_button(ui: &mut Ui, icon: Icon, label: &str, size: f32, active: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, 8.0, HOVER);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(rect, 8.0, Stroke::new(1.5, ACCENT), StrokeKind::Inside);
    }
    let color = match (enabled, active) {
        (false, _) => MUTED,
        (true, true) => ACCENT,
        (true, false) => TEXT,
    };
    paint_icon(ui.painter(), icon, rect.center(), size / 36.0, color);
    response.on_hover_text(label)
}

pub enum Step {
    /// −1 o +1 pasos.
    By(f64),
    Reset,
}

/// Fila de menú con un valor ajustable. Al pulsar el valor, vuelve al de partida.
pub fn stepper(ui: &mut Ui, label: &str, value: &str, hints: [&str; 2]) -> Option<Step> {
    let mut step = None;
    ui.horizontal(|ui| {
        ui.add_space(2.0);
        ui.label(egui::RichText::new(label).color(TEXT));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let mut button = |text: &str, width: f32, hint: &str, result: Step| {
                let button = egui::Button::new(text).min_size(vec2(width, 28.0));
                if ui.add(button).on_hover_text(hint).clicked() {
                    step = Some(result);
                }
            };
            button("+", 30.0, hints[1], Step::By(1.0));
            button(value, 72.0, tr::reset(), Step::Reset);
            button("−", 30.0, hints[0], Step::By(-1.0));
        });
    });
    step
}

pub fn entry_title(entry: &Entry) -> String {
    if !entry.title.is_empty() {
        return entry.title.clone();
    }
    let name = std::path::Path::new(&entry.path).file_name();
    name.map_or_else(|| entry.path.clone(), |n| n.to_string_lossy().into_owned())
}

/// Archivo reciente, con una barra que muestra por dónde va.
pub fn recent_row(ui: &mut Ui, entry: &Entry, height: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let title = entry_title(entry);
    let time = match (entry.position > 0.0, entry.duration > 0.0) {
        (true, _) => format!("{} / {}", format_time(entry.position), format_time(entry.duration)),
        (false, true) => format_time(entry.duration),
        (false, false) => String::new(),
    };
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{title} {time}")));

    let p = ui.painter();
    if response.hovered() || response.has_focus() {
        p.rect_filled(rect, 8.0, HOVER);
    }
    let inner = rect.shrink2(vec2(12.0, 6.0));
    let progress = entry.position > 0.0;
    let y = inner.center().y - if progress { 3.0 } else { 0.0 };
    let time = p.layout_no_wrap(time, FontId::proportional(13.0), MUTED);
    let width = inner.width() - time.size().x - 16.0;
    p.galley(pos2(inner.right() - time.size().x, y - time.size().y / 2.0), time, MUTED);

    let mut job = egui::text::LayoutJob::simple_singleline(title, FontId::proportional(15.0), TEXT);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    let title = p.layout_job(job);
    p.galley(pos2(inner.left(), y - title.size().y / 2.0), title, TEXT);

    if progress {
        let track = Rect::from_min_max(
            pos2(inner.left(), inner.bottom() - 1.0),
            pos2(inner.right(), inner.bottom() + 1.0),
        );
        p.rect_filled(track, 1.0, LINE);
        let done = (entry.position / entry.duration).clamp(0.0, 1.0) as f32;
        let end = egui::lerp(track.x_range(), done);
        p.rect_filled(Rect::from_min_max(track.min, pos2(end, track.bottom())), 1.0, ACCENT);
    }
    response.on_hover_text(&entry.path)
}

fn fraction_at(rect: Rect, pos: Pos2) -> f32 {
    ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0)
}

/// Devuelve el nuevo volumen si el usuario lo ha cambiado.
pub fn volume_slider(ui: &mut Ui, state: &State) -> Option<f64> {
    let (rect, response) = ui.allocate_exact_size(vec2(90.0, 28.0), Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::slider(true, state.volume, tr::volume()));
    let level = if state.muted { 0.0 } else { (state.volume / MAX_VOLUME) as f32 };
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), 4.0));
    let p = ui.painter();
    p.rect_filled(track, 2.0, LINE);
    let x = egui::lerp(track.x_range(), level);
    p.rect_filled(Rect::from_min_max(track.min, pos2(x, track.max.y)), 2.0, TEXT);
    // Marca del 100 %: por encima el sonido se amplifica.
    let full = egui::lerp(track.x_range(), (100.0 / MAX_VOLUME) as f32);
    p.vline(full, track.y_range().expand(3.0), Stroke::new(1.0, MUTED));
    p.circle_filled(pos2(x, track.center().y), if response.hovered() { 6.0 } else { 5.0 }, TEXT);

    let pos = response.interact_pointer_pos();
    response.on_hover_text(tr::volume_is(tr::percent(state.volume.round())));
    pos.map(|pos| (f64::from(fraction_at(track, pos)) * MAX_VOLUME).round())
}

pub enum Seek {
    /// El usuario está arrastrando: basta con ir al fotograma clave más cercano.
    Preview(f64),
    Commit(f64),
}

/// Línea de tiempo con búfer, capítulos y vista del instante bajo el puntero.
/// `dragged` conserva la posición mientras se arrastra.
pub fn timeline(ui: &mut Ui, state: &State, dragged: &mut Option<f64>) -> Option<Seek> {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click_and_drag());
    let duration = state.duration;
    let shown = dragged.unwrap_or(state.time);
    response.widget_info(|| WidgetInfo::slider(duration > 0.0, shown, tr::position()));

    let hot = response.hovered() || response.dragged();
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), if hot { 6.0 } else { 4.0 }));
    let p = ui.painter();
    p.rect_filled(track, 3.0, LINE);
    if duration <= 0.0 {
        *dragged = None;
        return None;
    }

    let x_of = |t: f64| egui::lerp(track.x_range(), (t / duration).clamp(0.0, 1.0) as f32);
    let until = |t: f64| Rect::from_min_max(track.min, pos2(x_of(t), track.max.y));
    p.rect_filled(until(state.cached_until), 3.0, CACHED);
    p.rect_filled(until(shown), 3.0, ACCENT);
    for chapter in state.chapters.iter().filter(|c| c.time > 0.0) {
        p.vline(x_of(chapter.time), track.y_range(), Stroke::new(2.0, BACKGROUND));
    }
    p.circle_filled(pos2(x_of(shown), track.center().y), if hot { 8.0 } else { 6.0 }, ACCENT);

    if let Some(pos) = response.hover_pos().or_else(|| response.interact_pointer_pos()) {
        let time = f64::from(fraction_at(track, pos)) * duration;
        paint_time_label(ui, track, pos.x, time, &state.chapters);
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let target = response.interact_pointer_pos().map(|p| f64::from(fraction_at(track, p)) * duration);
    if response.clicked() || response.drag_stopped() {
        let target = target.or(*dragged);
        *dragged = None;
        return target.map(Seek::Commit);
    }
    if response.dragged() {
        let changed = target != *dragged;
        *dragged = target;
        return target.filter(|_| changed).map(Seek::Preview);
    }
    None
}

fn paint_time_label(ui: &Ui, track: Rect, x: f32, time: f64, chapters: &[Chapter]) {
    let chapter = chapters.iter().rev().find(|c| c.time <= time).and_then(|c| c.title.as_deref());
    let text = match chapter {
        Some(title) => format!("{} · {title}", format_time(time)),
        None => format_time(time),
    };
    let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, ui.scope_id().with("time")));
    let galley = p.layout_no_wrap(text, FontId::proportional(13.0), TEXT);
    let size = galley.size() + vec2(14.0, 8.0);
    let half = size.x / 2.0;
    let x = x.clamp(track.left() + half, (track.right() - half).max(track.left() + half));
    let rect = Align2::CENTER_BOTTOM.anchor_size(pos2(x, track.top() - 10.0), size);
    p.rect_filled(rect, 6.0, PANEL);
    p.galley(rect.min + vec2(7.0, 4.0), galley, TEXT);
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Context, Event, Modifiers, PointerButton, RawInput, UiBuilder};

    /// Ejecuta un fotograma por cada grupo de eventos, con el vídeo avanzando entre ellos.
    fn run(frames: Vec<Vec<Event>>) -> Vec<Seek> {
        let ctx = Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 600.0));
        let mut state = State { duration: 100.0, ..State::default() };
        let mut dragged = None;
        let mut seeks = Vec::new();
        for (i, events) in frames.into_iter().enumerate() {
            let time = Some(i as f64 / 60.0);
            let input = RawInput { screen_rect: Some(screen), time, events, ..RawInput::default() };
            let mut output = ctx.run_ui(input, |ui| {
                ui.interact(screen, ui.scope_id().with("video"), Sense::click());
                let bar = Rect::from_min_max(pos2(0.0, 500.0), screen.max);
                ui.interact(bar, ui.scope_id().with("bar"), Sense::click_and_drag());
                ui.scope_builder(UiBuilder::new().max_rect(bar), |ui| {
                    seeks.extend(timeline(ui, &state, &mut dragged));
                });
            });
            output.textures_delta.clear();
            state.time += 1.0 / 60.0;
        }
        seeks
    }

    fn button(x: f32, pressed: bool) -> Event {
        let pos = pos2(x, 511.0);
        Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
    }

    fn moved(x: f32) -> Event {
        Event::PointerMoved(pos2(x, 511.0))
    }

    #[test]
    fn click_seeks_while_playing() {
        let seeks = run(vec![
            vec![],
            vec![moved(500.0)],
            vec![],
            vec![button(500.0, true)],
            vec![],
            vec![],
            vec![button(500.0, false)],
            vec![],
        ]);
        assert!(matches!(seeks.last(), Some(Seek::Commit(t)) if (t - 50.0).abs() < 1.0));
    }

    #[test]
    fn drag_previews_and_commits_once() {
        let seeks = run(vec![
            vec![],
            vec![moved(100.0)],
            vec![button(100.0, true)],
            vec![moved(300.0)],
            vec![],
            vec![moved(700.0)],
            vec![],
            vec![button(700.0, false)],
            vec![],
        ]);
        let commits: Vec<f64> =
            seeks.iter().filter_map(|s| if let Seek::Commit(t) = s { Some(*t) } else { None }).collect();
        assert_eq!(commits.len(), 1);
        assert!((commits[0] - 70.0).abs() < 1.0);
        assert!(seeks.iter().any(|s| matches!(s, Seek::Preview(t) if (t - 30.0).abs() < 1.0)));
    }
}
