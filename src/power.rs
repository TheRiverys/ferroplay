//! Evita que el equipo se suspenda o apague la pantalla durante la reproducción.

/// Debe llamarse siempre desde el mismo hilo: Windows asocia la petición al hilo que la hace.
#[cfg(windows)]
pub fn keep_awake(playing: bool, video: bool) {
    use std::cell::Cell;

    const CONTINUOUS: u32 = 0x8000_0000;
    const SYSTEM_REQUIRED: u32 = 0x1;
    const DISPLAY_REQUIRED: u32 = 0x2;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetThreadExecutionState(flags: u32) -> u32;
    }
    thread_local!(static LAST: Cell<u32> = const { Cell::new(CONTINUOUS) });

    let flags = match (playing, video) {
        (false, _) => CONTINUOUS,
        (true, false) => CONTINUOUS | SYSTEM_REQUIRED,
        (true, true) => CONTINUOUS | SYSTEM_REQUIRED | DISPLAY_REQUIRED,
    };
    if LAST.replace(flags) != flags {
        // SAFETY: función de Win32 sin punteros ni requisitos previos.
        unsafe { SetThreadExecutionState(flags) };
    }
}

#[cfg(not(windows))]
pub fn keep_awake(_playing: bool, _video: bool) {}
