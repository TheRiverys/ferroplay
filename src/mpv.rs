//! Envoltorio mínimo sobre la API C de libmpv (client.h, render.h y render_gl.h).
//!
//! La DLL se carga en tiempo de ejecución, así que no hace falta una biblioteca de importación.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::PathBuf;
use std::ptr::{from_mut, null, null_mut};
use std::sync::Arc;

#[cfg(windows)]
const LIB_NAME: &str = "libmpv-2.dll";
#[cfg(target_os = "macos")]
const LIB_NAME: &str = "libmpv.2.dylib";
#[cfg(all(unix, not(target_os = "macos")))]
const LIB_NAME: &str = "libmpv.so.2";

const FORMAT_STRING: c_int = 1;
const FORMAT_FLAG: c_int = 3;
const FORMAT_DOUBLE: c_int = 5;

const END_FILE_REASON_ERROR: c_int = 4;
const RENDER_UPDATE_FRAME: u64 = 1;

#[repr(C)]
struct RawEvent {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct RawProperty {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct RawEndFile {
    reason: c_int,
    error: c_int,
}

#[repr(C)]
struct RawHook {
    name: *const c_char,
    id: u64,
}

#[repr(C)]
struct RawLog {
    prefix: *const c_char,
    level: *const c_char,
    text: *const c_char,
}

#[repr(C)]
struct RenderParam {
    kind: c_int,
    data: *mut c_void,
}

impl RenderParam {
    const END: Self = Self { kind: 0, data: null_mut() };

    fn new<T>(kind: c_int, data: &mut T) -> Self {
        Self { kind, data: from_mut(data).cast() }
    }
}

#[repr(C)]
struct OpenGlInit {
    get_proc_address: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    ctx: *mut c_void,
}

#[repr(C)]
struct OpenGlFbo {
    fbo: c_int,
    w: c_int,
    h: c_int,
    internal_format: c_int,
}

type Handle = *mut c_void;
type Callback = unsafe extern "C" fn(*mut c_void);

/// Declara la tabla de funciones y cómo resolverla en la biblioteca.
macro_rules! api {
    ($($name:ident: fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        struct Api { $($name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)* }
        impl Api {
            unsafe fn load(lib: &libloading::Library) -> Result<Self, libloading::Error> {
                Ok(Self { $($name: unsafe { *lib.get(concat!(stringify!($name), "\0").as_bytes())? },)* })
            }
        }
    };
}

api! {
    mpv_create: fn() -> Handle;
    mpv_initialize: fn(Handle) -> c_int;
    mpv_terminate_destroy: fn(Handle);
    mpv_error_string: fn(c_int) -> *const c_char;
    mpv_free: fn(*mut c_void);
    mpv_set_option_string: fn(Handle, *const c_char, *const c_char) -> c_int;
    mpv_command_async: fn(Handle, u64, *const *const c_char) -> c_int;
    mpv_set_property_async: fn(Handle, u64, *const c_char, c_int, *mut c_void) -> c_int;
    mpv_set_property_string: fn(Handle, *const c_char, *const c_char) -> c_int;
    mpv_hook_add: fn(Handle, u64, *const c_char, c_int) -> c_int;
    mpv_hook_continue: fn(Handle, u64) -> c_int;
    mpv_get_property_string: fn(Handle, *const c_char) -> *mut c_char;
    mpv_observe_property: fn(Handle, u64, *const c_char, c_int) -> c_int;
    mpv_request_log_messages: fn(Handle, *const c_char) -> c_int;
    mpv_wait_event: fn(Handle, f64) -> *mut RawEvent;
    mpv_set_wakeup_callback: fn(Handle, Option<Callback>, *mut c_void);
    mpv_render_context_create: fn(*mut Handle, Handle, *mut RenderParam) -> c_int;
    mpv_render_context_set_update_callback: fn(Handle, Option<Callback>, *mut c_void);
    mpv_render_context_update: fn(Handle) -> u64;
    mpv_render_context_render: fn(Handle, *mut RenderParam) -> c_int;
    mpv_render_context_free: fn(Handle);
}

#[derive(Clone, Copy, Debug)]
pub enum Format {
    Flag,
    Double,
    /// Las propiedades estructuradas (pistas, lista, capítulos) llegan como JSON.
    Text,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// La propiedad no está disponible ahora mismo.
    Unavailable,
    Flag(bool),
    Double(f64),
    Text(String),
}

#[derive(Clone, Debug)]
pub enum Event {
    FileLoaded,
    /// `error` solo tiene valor si la reproducción terminó por un fallo.
    EndFile {
        error: Option<String>,
    },
    Property {
        id: u64,
        value: Value,
    },
    CommandFailed(String),
    /// El motor espera a `hook_continue` para seguir cargando el archivo.
    Hook {
        name: String,
        id: u64,
    },
    Log(String),
    Shutdown,
}

pub type Notify = Box<dyn Fn() + Send + Sync>;

unsafe extern "C" fn call_notify(ctx: *mut c_void) {
    // SAFETY: `ctx` apunta a un `Notify` que vive hasta que se retira el callback.
    unsafe { (*ctx.cast::<Notify>())() }
}

pub struct Mpv {
    api: Api,
    handle: Handle,
    // El doble Box da una dirección estable para el callback en C.
    wakeup: Option<Box<Notify>>,
}

// SAFETY: la API de cliente de libmpv admite llamadas desde cualquier hilo. La excepción es
// `mpv_wait_event`, que solo se invoca con `&mut Events`, del que existe una única instancia.
unsafe impl Send for Mpv {}
unsafe impl Sync for Mpv {}

/// Receptor único de eventos. No es clonable, para que solo un hilo espere eventos.
pub struct Events(Arc<Mpv>);

fn cstr(s: &str) -> Result<CString, String> {
    CString::new(s).map_err(|_| "el texto contiene un carácter nulo".to_owned())
}

/// `p` debe ser nulo o una cadena C válida.
unsafe fn text(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

fn load_library() -> Result<libloading::Library, String> {
    // En Windows solo se busca junto al ejecutable, para no cargar una DLL ajena del PATH.
    // Los tests se ejecutan desde una subcarpeta de target/<perfil>, así que en depuración se sube.
    let levels = if cfg!(debug_assertions) { 6 } else { 1 };
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut candidates: Vec<PathBuf> =
        exe.ancestors().skip(1).take(levels).map(|d| d.join(LIB_NAME)).filter(|p| p.exists()).collect();
    if !cfg!(windows) {
        candidates.push(LIB_NAME.into());
    }
    let path =
        candidates.first().ok_or_else(|| format!("No se encuentra {LIB_NAME} junto al ejecutable."))?;
    // SAFETY: cargar libmpv solo ejecuta sus inicializadores estándar.
    unsafe { libloading::Library::new(path) }.map_err(|e| format!("No se pudo cargar {LIB_NAME}: {e}"))
}

impl Mpv {
    /// Crea e inicializa el núcleo. `notify` se invoca desde otro hilo cuando hay eventos.
    pub fn new(options: &[(&str, &str)], notify: Option<Notify>) -> Result<(Arc<Self>, Events), String> {
        let lib = load_library()?;
        // SAFETY: las firmas coinciden con client.h y render.h de la API 2.x.
        let api = unsafe { Api::load(&lib) }.map_err(|e| format!("{LIB_NAME} no es compatible: {e}"))?;
        // libmpv puede conservar hilos internos: no se descarga nunca.
        std::mem::forget(lib);

        let handle = unsafe { (api.mpv_create)() };
        if handle.is_null() {
            return Err("No se pudo crear el motor de reproducción.".into());
        }
        let mut mpv = Self { api, handle, wakeup: None };
        for (name, value) in options {
            let (n, v) = (cstr(name)?, cstr(value)?);
            let code = unsafe { (mpv.api.mpv_set_option_string)(handle, n.as_ptr(), v.as_ptr()) };
            mpv.check(code).map_err(|e| format!("Opción {name}={value}: {e}"))?;
        }
        mpv.check(unsafe { (mpv.api.mpv_request_log_messages)(handle, c"error".as_ptr()) })?;
        mpv.check(unsafe { (mpv.api.mpv_initialize)(handle) })?;
        if let Some(notify) = notify {
            let mut boxed = Box::new(notify);
            let ctx = from_mut(&mut *boxed).cast();
            unsafe { (mpv.api.mpv_set_wakeup_callback)(handle, Some(call_notify), ctx) };
            mpv.wakeup = Some(boxed);
        }
        let mpv = Arc::new(mpv);
        Ok((Arc::clone(&mpv), Events(mpv)))
    }

    fn error_text(&self, code: c_int) -> String {
        unsafe { text((self.api.mpv_error_string)(code)) }
    }

    fn check(&self, code: c_int) -> Result<(), String> {
        if code < 0 { Err(self.error_text(code)) } else { Ok(()) }
    }

    /// Encola un comando sin bloquear; los fallos llegan como `Event::CommandFailed`.
    pub fn command(&self, args: &[&str]) -> Result<(), String> {
        let owned = args.iter().map(|a| cstr(a)).collect::<Result<Vec<_>, _>>()?;
        let mut ptrs: Vec<*const c_char> = owned.iter().map(|a| a.as_ptr()).collect();
        ptrs.push(null());
        self.check(unsafe { (self.api.mpv_command_async)(self.handle, 0, ptrs.as_ptr()) })
    }

    /// Cambia una propiedad sin bloquear.
    pub fn set(&self, name: &str, value: &Value) -> Result<(), String> {
        let name = cstr(name)?;
        // libmpv copia el dato antes de volver.
        let send = |format, data: *mut c_void| {
            self.check(unsafe {
                (self.api.mpv_set_property_async)(self.handle, 0, name.as_ptr(), format, data)
            })
        };
        match value {
            Value::Unavailable => Ok(()),
            Value::Flag(v) => {
                let mut v = c_int::from(*v);
                send(FORMAT_FLAG, from_mut(&mut v).cast())
            }
            Value::Double(v) => {
                let mut v = *v;
                send(FORMAT_DOUBLE, from_mut(&mut v).cast())
            }
            Value::Text(v) => {
                let v = cstr(v)?;
                let mut p = v.as_ptr();
                send(FORMAT_STRING, from_mut(&mut p).cast())
            }
        }
    }

    /// Cambia una propiedad y espera a que se aplique. Solo para el arranque y los ganchos.
    pub fn set_now(&self, name: &str, value: &str) -> Result<(), String> {
        let (name, value) = (cstr(name)?, cstr(value)?);
        self.check(unsafe { (self.api.mpv_set_property_string)(self.handle, name.as_ptr(), value.as_ptr()) })
    }

    /// Pide un `Event::Hook` en el punto `name` de la carga de cada archivo.
    pub fn hook(&self, name: &str) -> Result<(), String> {
        let name = cstr(name)?;
        self.check(unsafe { (self.api.mpv_hook_add)(self.handle, 0, name.as_ptr(), 0) })
    }

    pub fn hook_continue(&self, id: u64) -> Result<(), String> {
        self.check(unsafe { (self.api.mpv_hook_continue)(self.handle, id) })
    }

    /// Lectura síncrona. Evítala en el hilo de la interfaz: usa `observe`.
    pub fn get(&self, name: &str) -> Option<String> {
        let name = cstr(name).ok()?;
        let p = unsafe { (self.api.mpv_get_property_string)(self.handle, name.as_ptr()) };
        if p.is_null() {
            return None;
        }
        let s = unsafe { text(p) };
        unsafe { (self.api.mpv_free)(p.cast()) };
        Some(s)
    }

    pub fn observe(&self, id: u64, name: &str, format: Format) -> Result<(), String> {
        let name = cstr(name)?;
        let format = match format {
            Format::Flag => FORMAT_FLAG,
            Format::Double => FORMAT_DOUBLE,
            Format::Text => FORMAT_STRING,
        };
        self.check(unsafe { (self.api.mpv_observe_property)(self.handle, id, name.as_ptr(), format) })
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        unsafe {
            (self.api.mpv_set_wakeup_callback)(self.handle, None, null_mut());
            (self.api.mpv_terminate_destroy)(self.handle);
        }
    }
}

impl Events {
    /// Devuelve el siguiente evento relevante, esperando como mucho `timeout` segundos por cada uno.
    pub fn next(&mut self, timeout: f64) -> Option<Event> {
        let mpv = &self.0;
        loop {
            // SAFETY: el evento es válido hasta la siguiente llamada, y `&mut self` evita solapes.
            // Cada `data` tiene el tipo que client.h documenta para su `event_id`.
            let ev = unsafe { &*(mpv.api.mpv_wait_event)(mpv.handle, timeout) };
            return Some(match ev.event_id {
                0 => return None,
                1 => Event::Shutdown,
                2 => unsafe {
                    let log = &*ev.data.cast::<RawLog>();
                    let _ = log.level;
                    Event::Log(format!("{}: {}", text(log.prefix), text(log.text).trim_end()))
                },
                4 | 5 if ev.error < 0 => Event::CommandFailed(mpv.error_text(ev.error)),
                7 => {
                    let end = unsafe { &*ev.data.cast::<RawEndFile>() };
                    let failed = end.reason == END_FILE_REASON_ERROR;
                    Event::EndFile { error: failed.then(|| mpv.error_text(end.error)) }
                }
                8 => Event::FileLoaded,
                22 => unsafe {
                    let prop = &*ev.data.cast::<RawProperty>();
                    let _ = prop.name;
                    let value = match prop.format {
                        FORMAT_FLAG => Value::Flag(*prop.data.cast::<c_int>() != 0),
                        FORMAT_DOUBLE => Value::Double(*prop.data.cast::<f64>()),
                        FORMAT_STRING => Value::Text(text(*prop.data.cast::<*const c_char>())),
                        _ => Value::Unavailable,
                    };
                    Event::Property { id: ev.reply_userdata, value }
                },
                25 => unsafe {
                    let hook = &*ev.data.cast::<RawHook>();
                    Event::Hook { name: text(hook.name), id: hook.id }
                },
                _ => continue,
            });
        }
    }
}

pub type GetProcAddress = Arc<dyn Fn(&CStr) -> *const c_void + Send + Sync>;

unsafe extern "C" fn get_proc_address(ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    // SAFETY: `ctx` apunta al cargador que `RenderContext` mantiene vivo.
    unsafe { (*ctx.cast::<GetProcAddress>())(CStr::from_ptr(name)).cast_mut() }
}

/// Salida de vídeo de libmpv sobre un contexto OpenGL ajeno.
///
/// Debe crearse, usarse y destruirse con ese contexto activo.
pub struct RenderContext {
    mpv: Arc<Mpv>,
    ctx: Handle,
    _notify: Box<Notify>,
    _loader: Box<GetProcAddress>,
}

// SAFETY: solo se usa desde el hilo que posee el contexto OpenGL; el tipo no es `Sync`.
unsafe impl Send for RenderContext {}

impl RenderContext {
    pub fn new(mpv: Arc<Mpv>, loader: GetProcAddress, notify: Notify) -> Result<Self, String> {
        let mut loader = Box::new(loader);
        let mut notify = Box::new(notify);
        let mut init = OpenGlInit { get_proc_address, ctx: from_mut(&mut *loader).cast() };
        let mut params = [
            RenderParam { kind: 1, data: c"opengl".as_ptr().cast_mut().cast() },
            RenderParam::new(2, &mut init),
            RenderParam::END,
        ];
        let mut ctx = null_mut();
        mpv.check(unsafe { (mpv.api.mpv_render_context_create)(&mut ctx, mpv.handle, params.as_mut_ptr()) })
            .map_err(|e| format!("No se pudo iniciar la salida de vídeo OpenGL: {e}"))?;
        let data = from_mut(&mut *notify).cast();
        unsafe { (mpv.api.mpv_render_context_set_update_callback)(ctx, Some(call_notify), data) };
        Ok(Self { mpv, ctx, _notify: notify, _loader: loader })
    }

    /// Indica si hay un fotograma nuevo que dibujar.
    pub fn has_new_frame(&self) -> bool {
        unsafe { (self.mpv.api.mpv_render_context_update)(self.ctx) & RENDER_UPDATE_FRAME != 0 }
    }

    /// Dibuja el fotograma actual en `fbo`, con el origen abajo a la izquierda.
    pub fn render(&self, fbo: i32, w: i32, h: i32, internal_format: i32) -> Result<(), String> {
        let mut target = OpenGlFbo { fbo, w, h, internal_format };
        let mut flip_y: c_int = 1;
        let mut block: c_int = 0;
        let mut params = [
            RenderParam::new(3, &mut target),
            RenderParam::new(4, &mut flip_y),
            // No retener el hilo de la interfaz hasta la hora exacta del fotograma.
            RenderParam::new(12, &mut block),
            RenderParam::END,
        ];
        self.mpv.check(unsafe { (self.mpv.api.mpv_render_context_render)(self.ctx, params.as_mut_ptr()) })
    }
}

impl Drop for RenderContext {
    fn drop(&mut self) {
        unsafe {
            (self.mpv.api.mpv_render_context_set_update_callback)(self.ctx, None, null_mut());
            (self.mpv.api.mpv_render_context_free)(self.ctx);
        }
    }
}
