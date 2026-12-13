//! Ventana única: un segundo arranque entrega sus archivos al que ya está abierto.

/// Resultado de intentar ser la instancia principal.
pub enum Launch {
    /// Esta es la ventana principal. Sin servidor si el sistema no lo permite.
    Main(Option<Server>),
    /// Los archivos ya están en manos de la otra ventana.
    Delivered,
}

#[cfg(windows)]
pub use windows::{Server, claim, mark_running};

#[cfg(windows)]
mod windows {
    use super::Launch;
    use std::ffi::OsStr;
    use std::fs::{File, OpenOptions};
    use std::hash::{DefaultHasher, Hash, Hasher};
    use std::io::{Read, Write};
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{
        ERROR_NO_DATA, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND};
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
        PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
    };
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
    use windows_sys::w;

    const MAX_MESSAGE: u64 = 1 << 20;

    pub struct Server(File);

    /// Marca que dura hasta que termina el proceso. El instalador de las actualizaciones espera a
    /// que no quede ninguna antes de sustituir los archivos.
    pub fn mark_running() {
        // SAFETY: el nombre termina en cero y el descriptor de seguridad puede ser nulo.
        unsafe { CreateMutexW(std::ptr::null(), 0, w!("FerroPlayAbierto")) };
    }

    /// Un nombre por carpeta de datos, que ya es distinta para cada usuario.
    fn pipe_name() -> String {
        let mut hasher = DefaultHasher::new();
        ferroplay::store::data_dir().hash(&mut hasher);
        format!(r"\\.\pipe\ferroplay-{:016x}", hasher.finish())
    }

    fn create(name: &str) -> Option<Server> {
        let wide: Vec<u16> = OsStr::new(name).encode_wide().chain([0]).collect();
        // Los permisos por defecto solo dejan escribir a este usuario, al sistema y a los
        // administradores; `FIRST_PIPE_INSTANCE` hace que falle si ya existe.
        // SAFETY: `wide` termina en cero y el descriptor de seguridad puede ser nulo.
        let handle = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                0,
                64 * 1024,
                0,
                std::ptr::null(),
            )
        };
        // SAFETY: el identificador es válido y pasa a ser propiedad del `File`.
        (handle != INVALID_HANDLE_VALUE).then(|| Server(unsafe { File::from_raw_handle(handle) }))
    }

    /// Intenta ser la ventana principal o, si ya hay una, le entrega `files`.
    pub fn claim(files: &[String]) -> Launch {
        claim_as(&pipe_name(), files)
    }

    fn claim_as(name: &str, files: &[String]) -> Launch {
        // Al abrir varios archivos a la vez desde el Explorador, cada proceso espera su turno
        // mientras la primera ventana termina de arrancar.
        for _ in 0..100 {
            if let Some(server) = create(name) {
                return Launch::Main(Some(server));
            }
            match OpenOptions::new().write(true).open(name) {
                Ok(mut pipe) => {
                    // SAFETY: sin punteros. Cede a la otra ventana el permiso para ponerse delante.
                    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
                    let message = serde_json::to_vec(files).unwrap_or_default();
                    return if pipe.write_all(&message).is_ok() {
                        Launch::Delivered
                    } else {
                        Launch::Main(None)
                    };
                }
                // Ocupada, o cerrándose en este momento: se vuelve a intentar.
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                // Por ejemplo, la otra ventana se abrió como administrador.
                Err(_) => return Launch::Main(None),
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Launch::Main(None)
    }

    impl Server {
        /// Atiende las entregas en otro hilo durante toda la vida del programa.
        pub fn listen(mut self, deliver: impl Fn(Vec<String>) + Send + 'static) {
            std::thread::spawn(move || {
                loop {
                    let handle = self.0.as_raw_handle();
                    // SAFETY: `handle` es la tubería de `self`, abierta en modo síncrono.
                    let connected = unsafe { ConnectNamedPipe(handle, std::ptr::null_mut()) } != 0;
                    if !connected {
                        let error = std::io::Error::last_os_error().raw_os_error().unwrap_or(0) as u32;
                        // El otro proceso llegó antes de esta llamada y puede que ya haya terminado:
                        // en ambos casos su mensaje está esperando en la tubería.
                        if error != ERROR_PIPE_CONNECTED && error != ERROR_NO_DATA {
                            return;
                        }
                    }
                    let mut message = Vec::new();
                    let read = (&mut self.0).take(MAX_MESSAGE).read_to_end(&mut message);
                    // SAFETY: igual que arriba.
                    unsafe { DisconnectNamedPipe(handle) };
                    if read.is_ok()
                        && let Ok(files) = serde_json::from_slice(&message)
                    {
                        deliver(files);
                    }
                }
            });
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::sync::mpsc::channel;

        fn file(i: usize) -> Vec<String> {
            vec![format!("{i}.mkv")]
        }

        /// Como al abrir varios vídeos a la vez desde el Explorador.
        #[test]
        fn one_window_receives_every_file() {
            let name = format!(r"\\.\pipe\ferroplay-prueba-{}", std::process::id());
            let Launch::Main(Some(server)) = claim_as(&name, &file(0)) else {
                panic!("debía ser la principal")
            };
            let others: Vec<_> = (1..8)
                .map(|i| {
                    let name = name.clone();
                    std::thread::spawn(move || matches!(claim_as(&name, &file(i)), Launch::Delivered))
                })
                .collect();
            // La ventana tarda en arrancar: el primer mensaje llega sin nadie escuchando.
            std::thread::sleep(Duration::from_millis(400));
            let (tx, received) = channel();
            server.listen(move |files| tx.send(files).unwrap());
            assert!(others.into_iter().all(|t| t.join().unwrap()));
            let mut files: Vec<_> =
                (1..8).flat_map(|_| received.recv_timeout(Duration::from_secs(5)).unwrap()).collect();
            files.sort();
            assert_eq!(files, (1..8).flat_map(file).collect::<Vec<_>>());
        }
    }
}

#[cfg(not(windows))]
pub fn mark_running() {}

#[cfg(not(windows))]
pub struct Server;

#[cfg(not(windows))]
impl Server {
    pub fn listen(self, _deliver: impl Fn(Vec<String>) + Send + 'static) {}
}

#[cfg(not(windows))]
pub fn claim(_files: &[String]) -> Launch {
    Launch::Main(None)
}
