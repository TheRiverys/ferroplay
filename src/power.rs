//! Evita que el equipo se suspenda o apague la pantalla durante la reproducción.

/// Debe llamarse siempre desde el mismo hilo: Windows asocia la petición al hilo que la hace.
#[cfg(windows)]
pub fn keep_awake(playing: bool, video: bool) {
    use std::cell::Cell;
    use windows_sys::Win32::System::Power::{
        ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
    };

    thread_local!(static LAST: Cell<u32> = const { Cell::new(ES_CONTINUOUS) });

    let flags = match (playing, video) {
        (false, _) => ES_CONTINUOUS,
        (true, false) => ES_CONTINUOUS | ES_SYSTEM_REQUIRED,
        (true, true) => ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED,
    };
    if LAST.replace(flags) != flags {
        // SAFETY: función de Win32 sin punteros ni requisitos previos.
        unsafe { SetThreadExecutionState(flags) };
    }
}

#[cfg(not(windows))]
pub fn keep_awake(_playing: bool, _video: bool) {}
