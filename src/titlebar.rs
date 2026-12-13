//! Barra de título propia: se superpone al vídeo y se oculta con los controles. En Windows sustituye a
//! la del sistema, que sigue encargándose de mover, acoplar y redimensionar la ventana.

use crate::widgets::{self, HOVER, MUTED, TEXT};
use eframe::egui::{
    self, Color32, CornerRadius, FontId, Mesh, Painter, Rect, Role, Sense, Shape, Stroke, StrokeKind, Ui,
    ViewportCommand, WidgetInfo, pos2, vec2,
};
use nitela::tr;

const HEIGHT: f32 = 40.0;
const BUTTON_WIDTH: f32 = 44.0;
const DANGER: Color32 = Color32::from_rgb(208, 56, 72);

/// Lo que ocupa la barra por arriba.
pub fn height(fullscreen: bool) -> f32 {
    if fullscreen || !cfg!(windows) { 0.0 } else { HEIGHT }
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Minimize,
    Maximize,
    Close,
}

/// Sombra que deja leer la barra sobre cualquier imagen sin taparla con un bloque de color.
pub fn paint_shade(p: &Painter, video: Rect) {
    const STEPS: usize = 12;
    let mut mesh = Mesh::default();
    for i in 0..=STEPS {
        let t = i as f32 / STEPS as f32;
        // Se apaga con suavidad, sin un borde visible al final.
        let color = Color32::from_black_alpha((190.0 * (1.0 - t).powf(1.6)) as u8);
        let y = video.top() + t * HEIGHT * 2.0;
        mesh.colored_vertex(pos2(video.left(), y), color);
        mesh.colored_vertex(pos2(video.right(), y), color);
        if i > 0 {
            let n = 2 * i as u32;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n, n + 1);
        }
    }
    p.add(Shape::mesh(mesh));
}

/// Dibuja la barra en lo alto de `window`. El título no pasa de `title_end`.
pub fn show(ui: &mut Ui, window: Rect, title: &str, title_end: f32) -> Zones {
    let bar = Rect::from_min_size(window.min, vec2(window.width(), HEIGHT));
    let (maximized, focused) = ui.input(|i| {
        let v = i.viewport();
        (v.maximized.unwrap_or(false), v.focused.unwrap_or(true))
    });
    let color = if focused { TEXT } else { MUTED };
    // Evita que los clics sobre la barra lleguen al vídeo.
    ui.interact(bar, ui.scope_id().with("titlebar"), Sense::CLICK | Sense::DRAG);

    let logo = Rect::from_center_size(pos2(bar.left() + 23.0, bar.center().y), vec2(18.0, 18.0));
    widgets::paint_logo(ui.painter(), logo);
    let buttons = bar.right() - 3.0 * BUTTON_WIDTH;
    let start = logo.right() + 10.0;
    let mut job = egui::text::LayoutJob::simple_singleline(title.into(), FontId::proportional(14.0), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(title_end.min(buttons) - start - 12.0);
    let text = ui.painter().layout_job(job);
    ui.painter().galley(pos2(start, bar.center().y - text.size().y / 2.0), text, color);

    for (i, action) in [Action::Minimize, Action::Maximize, Action::Close].into_iter().enumerate() {
        let min = pos2(buttons + i as f32 * BUTTON_WIDTH, bar.top());
        let rect = Rect::from_min_size(min, vec2(BUTTON_WIDTH, HEIGHT));
        if button(ui, rect, action, maximized, color) {
            ui.ctx().send_viewport_cmd(match action {
                Action::Minimize => ViewportCommand::Minimized(true),
                Action::Maximize => ViewportCommand::Maximized(!maximized),
                Action::Close => ViewportCommand::Close,
            });
        }
    }
    Zones { height: HEIGHT, buttons, maximize: buttons + BUTTON_WIDTH }
}

/// Responde hasta el borde de la ventana, aunque el realce sea más pequeño: con la ventana maximizada
/// basta con llevar el ratón a la esquina para cerrar.
fn button(ui: &Ui, rect: Rect, action: Action, maximized: bool, color: Color32) -> bool {
    // Sin parada de tabulador, como los botones de Windows.
    let response = ui.interact(rect, ui.scope_id().with(("window", action as u8)), Sense::CLICK);
    let label = match action {
        Action::Minimize => tr::window_minimize(),
        Action::Maximize if maximized => tr::window_restore(),
        Action::Maximize => tr::window_maximize(),
        Action::Close => tr::window_close(),
    };
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));

    let p = ui.painter();
    let mut color = color;
    if response.hovered() {
        let fill = if action == Action::Close { DANGER } else { HOVER };
        let fill = if response.is_pointer_button_down_on() { fill.gamma_multiply(0.75) } else { fill };
        p.rect_filled(Rect::from_center_size(rect.center(), vec2(36.0, 28.0)), 8.0, fill);
        color = if action == Action::Close { Color32::WHITE } else { TEXT };
    }
    let stroke = Stroke::new(1.2, color);
    // Centrado en un píxel para que las líneas rectas salgan nítidas.
    let c = rect.center();
    let c = pos2(p.round_to_pixel_center(c.x), p.round_to_pixel_center(c.y));
    let square = |x: f32, y: f32, size: f32| Rect::from_min_size(c + vec2(x, y), vec2(size, size));
    match action {
        Action::Minimize => {
            p.hline(c.x - 5.0..=c.x + 5.0, c.y, stroke);
        }
        Action::Maximize if maximized => {
            p.rect_stroke(square(-5.0, -2.0, 7.0), 1.5, stroke, StrokeKind::Middle);
            // De la ventana de detrás solo asoman dos lados.
            let behind = [(-2.0, -5.0), (3.6, -5.0), (5.0, -3.6), (5.0, 2.0)];
            p.add(Shape::line(behind.map(|(x, y)| c + vec2(x, y)).to_vec(), stroke));
        }
        Action::Maximize => {
            p.rect_stroke(square(-5.0, -5.0, 10.0), CornerRadius::same(2), stroke, StrokeKind::Middle);
        }
        Action::Close => {
            p.line_segment([c + vec2(-4.5, -4.5), c + vec2(4.5, 4.5)], stroke);
            p.line_segment([c + vec2(4.5, -4.5), c + vec2(-4.5, 4.5)], stroke);
        }
    }
    response.clicked()
}

/// Partes de la barra de las que se encarga Windows, en puntos: hasta `buttons` se arrastra la ventana.
#[derive(Clone, Copy)]
pub struct Zones {
    height: f32,
    buttons: f32,
    maximize: f32,
}

#[cfg(windows)]
pub use native::WindowFrame;

#[cfg(windows)]
mod native {
    use super::{BUTTON_WIDTH, Zones};
    use crate::widgets::LINE;
    use eframe::CreationContext;
    use eframe::egui::Context;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::ffi::c_void;
    use std::mem::{size_of, size_of_val, zeroed};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
        DwmSetWindowAttribute,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect, ScreenToClient,
    };
    use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetCapture, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent,
    };
    use windows_sys::Win32::UI::Shell::{
        ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, APPBARDATA, DefSubclassProc,
        SHAppBarMessage, SetWindowSubclass,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClientRect, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT, HTMAXBUTTON,
        HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, IsZoomed, NCCALCSIZE_PARAMS, WM_LBUTTONDOWN, WM_LBUTTONUP,
        WM_MOUSEMOVE, WM_NCCALCSIZE, WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP,
        WM_NCMOUSELEAVE, WM_NCMOUSEMOVE, WM_NCRBUTTONDOWN, WM_NCRBUTTONUP,
    };

    /// Ancho del borde desde el que se cambia el tamaño, en puntos.
    const GRIP: f32 = 6.0;

    /// Medidas en píxeles, como las da Windows.
    #[derive(Clone, Copy, Default)]
    struct Layout {
        /// Cero si los bordes no cambian el tamaño.
        grip: i32,
        /// Cero si la barra está oculta o hay un menú abierto, que se cierra al pulsar en ella.
        height: i32,
        buttons: i32,
        maximize: (i32, i32),
    }

    struct Shared {
        ctx: Context,
        layout: Mutex<Layout>,
        /// El ratón se ha movido por la barra, donde egui no lo ve.
        moved: AtomicBool,
        /// El ratón está sobre el botón de maximizar.
        on_maximize: AtomicBool,
    }

    /// Acuerdo con Windows sobre qué es cada parte de la ventana. Dura lo mismo que el programa.
    pub struct WindowFrame(&'static Shared);

    impl WindowFrame {
        pub fn install(cc: &CreationContext<'_>) -> Option<Self> {
            let RawWindowHandle::Win32(handle) = cc.window_handle().ok()?.as_raw() else { return None };
            let window = handle.hwnd.get() as HWND;
            let shared: &'static Shared = Box::leak(Box::new(Shared {
                ctx: cc.egui_ctx.clone(),
                layout: Mutex::default(),
                moved: AtomicBool::new(false),
                on_maximize: AtomicBool::new(false),
            }));
            let [r, g, b, _] = LINE.to_array();
            let border = u32::from_le_bytes([r, g, b, 0]);
            // SAFETY: la ventana existe, es de este hilo y `shared` no se libera nunca.
            unsafe {
                // En Windows 10, que no tiene estas opciones, fallan sin consecuencias.
                set_attribute(window, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND as u32);
                set_attribute(window, DWMWA_BORDER_COLOR, border);
                set_attribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE, 1);
                SetWindowSubclass(window, Some(procedure), 1, std::ptr::from_ref(shared) as usize);
            }
            Some(Self(shared))
        }

        /// `zones` falta si la barra no debe responder a Windows.
        pub fn set(&self, zones: Option<Zones>, resizable: bool, scale: f32) {
            let px = |points: f32| (points * scale).round() as i32;
            let mut layout = Layout { grip: if resizable { px(GRIP) } else { 0 }, ..Layout::default() };
            if let Some(z) = zones {
                layout.height = px(z.height);
                layout.buttons = px(z.buttons);
                layout.maximize = (px(z.maximize), px(z.maximize + BUTTON_WIDTH));
            }
            *self.0.layout.lock().unwrap() = layout;
        }

        pub fn moved(&self) -> bool {
            self.0.moved.swap(false, Relaxed)
        }
    }

    /// SAFETY: `window` debe ser una ventana propia.
    unsafe fn set_attribute(window: HWND, attribute: i32, value: u32) {
        let pointer = std::ptr::from_ref(&value).cast::<c_void>();
        unsafe { DwmSetWindowAttribute(window, attribute as u32, pointer, size_of_val(&value) as u32) };
    }

    /// Qué parte de una ventana de `size` píxeles hay en (`x`, `y`).
    fn hit(layout: Layout, size: (i32, i32), x: i32, y: i32) -> u32 {
        let Layout { grip, height, buttons, maximize } = layout;
        // Las esquinas se cogen desde un poco más lejos.
        let near = |distance: i32, across: bool| distance < if across { 2 * grip } else { grip };
        let (left, right, top, bottom) = (x, size.0 - 1 - x, y, size.1 - 1 - y);
        let sides = near(left, false) || near(right, false);
        let ends = near(top, false) || near(bottom, false);
        if sides || ends {
            let horizontal = (near(left, ends), near(right, ends));
            let vertical = (near(top, sides), near(bottom, sides));
            return match (horizontal, vertical) {
                ((true, _), (true, _)) => HTTOPLEFT,
                ((_, true), (true, _)) => HTTOPRIGHT,
                ((true, _), (_, true)) => HTBOTTOMLEFT,
                ((_, true), (_, true)) => HTBOTTOMRIGHT,
                ((true, _), _) => HTLEFT,
                ((_, true), _) => HTRIGHT,
                (_, (true, _)) => HTTOP,
                _ => HTBOTTOM,
            };
        }
        match x {
            _ if y >= height => HTCLIENT,
            x if x < buttons => HTCAPTION,
            // Con esta respuesta, Windows 11 ofrece aquí sus diseños de ventanas.
            x if (maximize.0..maximize.1).contains(&x) => HTMAXBUTTON,
            _ => HTCLIENT,
        }
    }

    fn point(lparam: LPARAM) -> POINT {
        POINT { x: i32::from(lparam as i16), y: i32::from((lparam >> 16) as i16) }
    }

    /// SAFETY: `window` debe ser una ventana propia.
    unsafe fn hit_screen(window: HWND, shared: &Shared, mut at: POINT) -> u32 {
        unsafe {
            let mut area: RECT = zeroed();
            ScreenToClient(window, &mut at);
            GetClientRect(window, &mut area);
            let mut layout = *shared.layout.lock().unwrap();
            if IsZoomed(window) != 0 {
                layout.grip = 0;
            }
            hit(layout, (area.right, area.bottom), at.x, at.y)
        }
    }

    /// SAFETY: la llama Windows con los datos que se le dieron en `install`.
    unsafe extern "system" fn procedure(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        data: usize,
    ) -> LRESULT {
        unsafe {
            let shared = &*(data as *const Shared);
            let next = |message, wparam, lparam| DefSubclassProc(window, message, wparam, lparam);
            let on_maximize = wparam as u32 == HTMAXBUTTON;
            // Para Windows, el botón de maximizar no es parte del contenido: sus mensajes del ratón se
            // convierten en los normales y egui lo trata como a cualquier otro botón.
            let forward = |message, buttons| {
                let mut at = point(lparam);
                ScreenToClient(window, &mut at);
                next(message, buttons, (at.y << 16 | at.x & 0xFFFF) as LPARAM)
            };
            match message {
                WM_NCHITTEST => hit_screen(window, shared, point(lparam)) as LRESULT,
                WM_NCCALCSIZE if wparam != 0 => {
                    let params = lparam as *mut NCCALCSIZE_PARAMS;
                    let proposed = (*params).rgrc[0];
                    let monitor = monitor_rect(&proposed);
                    if same(&proposed, &monitor) {
                        // A pantalla completa no hay marco, ni siquiera el de un píxel que da la sombra.
                        return 0;
                    }
                    let result = next(message, wparam, lparam);
                    if IsZoomed(window) != 0 {
                        leave_taskbar_edge(&mut (*params).rgrc[0], monitor);
                    }
                    result
                }
                WM_NCMOUSEMOVE => {
                    shared.moved.store(true, Relaxed);
                    shared.ctx.request_repaint();
                    let was = shared.on_maximize.swap(on_maximize, Relaxed);
                    if on_maximize {
                        forward(WM_MOUSEMOVE, 0);
                        announce_leave(window);
                    } else if was {
                        next(WM_MOUSELEAVE, 0, 0);
                    }
                    next(message, wparam, lparam)
                }
                // Al convertir los mensajes, Windows avisa de que el ratón no está sobre el contenido. Si
                // sale del botón, el aviso es `WM_NCMOUSELEAVE`, que nunca se descarta.
                WM_MOUSELEAVE if shared.on_maximize.load(Relaxed) => 0,
                // Mientras se mantiene pulsado, los mensajes ya llegan como los del contenido.
                WM_NCMOUSELEAVE | WM_MOUSEMOVE if GetCapture() != window => {
                    if shared.on_maximize.swap(false, Relaxed) {
                        next(WM_MOUSELEAVE, 0, 0);
                    }
                    next(message, wparam, lparam)
                }
                WM_LBUTTONUP if shared.on_maximize.load(Relaxed) => {
                    let result = next(message, wparam, lparam);
                    announce_leave(window);
                    result
                }
                WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if on_maximize => {
                    // Con un toque en la pantalla no hay movimiento previo que dé la posición.
                    forward(WM_MOUSEMOVE, 0);
                    forward(WM_LBUTTONDOWN, 1)
                }
                WM_NCLBUTTONUP if on_maximize => forward(WM_LBUTTONUP, 0),
                WM_NCRBUTTONDOWN | WM_NCRBUTTONUP if on_maximize => 0,
                _ => next(message, wparam, lparam),
            }
        }
    }

    /// Pide `WM_NCMOUSELEAVE` para cuando el ratón salga de la barra, o ya mismo si está fuera.
    ///
    /// SAFETY: `window` debe ser una ventana propia.
    unsafe fn announce_leave(window: HWND) {
        let mut track = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE | TME_NONCLIENT,
            hwndTrack: window,
            dwHoverTime: 0,
        };
        unsafe { TrackMouseEvent(&mut track) };
    }

    fn same(a: &RECT, b: &RECT) -> bool {
        (a.left, a.top, a.right, a.bottom) == (b.left, b.top, b.right, b.bottom)
    }

    fn monitor_rect(rect: &RECT) -> RECT {
        // SAFETY: estructuras locales del tamaño que se indica.
        unsafe {
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..zeroed() };
            GetMonitorInfoW(MonitorFromRect(rect, MONITOR_DEFAULTTONEAREST), &mut info);
            info.rcMonitor
        }
    }

    /// Si la barra de tareas se oculta sola, una ventana maximizada debe dejarle libre el borde o no
    /// volvería a salir al acercar el ratón.
    fn leave_taskbar_edge(client: &mut RECT, monitor: RECT) {
        const EDGE: i32 = 2;
        let hidden_at = |edge| {
            // SAFETY: estructura local del tamaño que se indica.
            unsafe {
                let mut data = APPBARDATA {
                    cbSize: size_of::<APPBARDATA>() as u32,
                    uEdge: edge,
                    rc: monitor,
                    ..zeroed()
                };
                SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut data) != 0
            }
        };
        if hidden_at(ABE_BOTTOM) {
            client.bottom -= EDGE;
        } else if hidden_at(ABE_TOP) {
            client.top += EDGE;
        } else if hidden_at(ABE_LEFT) {
            client.left += EDGE;
        } else if hidden_at(ABE_RIGHT) {
            client.right -= EDGE;
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        const SIZE: (i32, i32) = (1000, 600);
        const LAYOUT: Layout = Layout { grip: 6, height: 40, buttons: 868, maximize: (912, 956) };

        #[test]
        fn window_parts() {
            let at = |x, y| hit(LAYOUT, SIZE, x, y);
            assert_eq!(at(400, 20), HTCAPTION);
            assert_eq!(at(880, 20), HTCLIENT, "minimizar");
            assert_eq!(at(930, 20), HTMAXBUTTON);
            assert_eq!(at(980, 20), HTCLIENT, "cerrar");
            assert_eq!(at(400, 40), HTCLIENT, "debajo de la barra");
            assert_eq!(at(400, 5), HTTOP);
            assert_eq!(at(400, 599), HTBOTTOM);
            assert_eq!(at(0, 300), HTLEFT);
            assert_eq!(at(999, 300), HTRIGHT);
            assert_eq!(at(10, 2), HTTOPLEFT);
            assert_eq!(at(2, 10), HTTOPLEFT);
            assert_eq!(at(998, 8), HTTOPRIGHT);
            assert_eq!(at(8, 598), HTBOTTOMLEFT);
            assert_eq!(at(995, 595), HTBOTTOMRIGHT);
        }

        #[test]
        fn maximized_window_has_no_grips() {
            let layout = Layout { grip: 0, ..LAYOUT };
            assert_eq!(hit(layout, SIZE, 999, 0), HTCLIENT, "la esquina cierra");
            assert_eq!(hit(layout, SIZE, 0, 0), HTCAPTION);
            assert_eq!(hit(layout, SIZE, 930, 0), HTMAXBUTTON);
        }

        #[test]
        fn hidden_bar_only_resizes() {
            let layout = Layout { grip: 6, ..Layout::default() };
            assert_eq!(hit(layout, SIZE, 400, 20), HTCLIENT);
            assert_eq!(hit(layout, SIZE, 400, 0), HTTOP);
            assert_eq!(hit(Layout::default(), SIZE, 0, 0), HTCLIENT, "a pantalla completa");
        }
    }
}

/// Fuera de Windows se mantiene la barra del sistema.
#[cfg(not(windows))]
pub struct WindowFrame;

#[cfg(not(windows))]
impl WindowFrame {
    pub fn install(_cc: &eframe::CreationContext<'_>) -> Option<Self> {
        None
    }

    pub fn set(&self, _zones: Option<Zones>, _resizable: bool, _scale: f32) {}

    pub fn moved(&self) -> bool {
        false
    }
}
