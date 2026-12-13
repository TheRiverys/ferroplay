# Nitela

Reproductor de vídeo y audio para Windows, escrito en Rust. La interfaz es propia (egui) y la
reproducción la hace [libmpv](https://mpv.io), que decodifica con FFmpeg y usa la tarjeta gráfica
cuando puede.

El nombre viene del latín *nitela*, «brillo». Hasta la versión 0.3.0 se llamaba FerroPlay.

## Formatos

| | Comprobados con `cargo test` | Compatibles a través de FFmpeg, sin prueba propia |
|---|---|---|
| Vídeo | H.264 (8 y 10 bits), H.265 (SDR y HDR10), AV1, VP8, VP9, MPEG-2, MPEG-4/Xvid, WMV2, ProRes, MJPEG, FLV1 | VC-1, MPEG-1, Theora, DNxHD y otros |
| Audio | AAC, MP3, MP2, Opus, Vorbis, FLAC, ALAC, PCM, AC-3, E-AC-3, DTS, TrueHD, WMA | DTS-HD, APE, WavPack y otros |
| Contenedores | MP4, MKV, WebM, MOV, AVI, TS, MPG, WMV, FLV, M4A, OGG, WAV | M2TS, VOB, 3GP, MXF y otros |
| Subtítulos | SRT, ASS | SSA, VTT, PGS, VobSub |

Limitaciones:

- No reproduce contenido protegido con DRM ni Blu-ray cifrados.
- El vídeo se muestra sin recomprimir, con el escalado de máxima calidad de mpv. El vídeo HDR se convierte a SDR.
- Dolby Atmos y DTS:X suenan como multicanal normal.

## Compilar

Requiere Windows 11 x64, [Rust](https://rustup.rs) y las herramientas de C++ de Visual Studio.

```powershell
powershell -ExecutionPolicy Bypass -File scripts\get-libmpv.ps1
cargo build --release
```

El primer comando descarga libmpv (28 MB) y comprueba su SHA-256. Si esa versión ya no está
publicada, pasa otra con `-Url` y `-Sha256`.

Para llevar el reproductor a otro sitio, copia juntos `nitela.exe` y `libmpv-2.dll`, que quedan
en `target\release`, o crea el instalador.

## Instalador

Con [Inno Setup 6](https://jrsoftware.org/isinfo.php) instalado:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\make-installer.ps1
```

Deja `Nitela-<versión>-setup.exe` en `dist`. Instala solo para el usuario actual, sin permisos
de administrador, y añade Nitela a «Abrir con». Windows no deja que un programa se ponga como
predeterminado por su cuenta: el último paso abre la página de Configuración donde se elige. El
instalador no está firmado, así que Windows puede mostrar un aviso al abrirlo.

El logotipo se dibuja con `scripts\make-icon.ps1`, que genera los dos archivos de `assets`.

Si encuentra FerroPlay, lo desinstala y conserva sus ajustes y su historial.

## Actualizaciones

La copia instalada busca una vez al día si hay una versión más nueva en las
[publicaciones de este repositorio](https://github.com/TheRiverys/nitela/releases). Si la hay, la
descarga, comprueba su SHA-256 y la instala al cerrar el programa, o en el momento con
`Reiniciar y actualizar`. En `•••` se puede buscar a mano o desactivar. Las copias sin instalar no se
actualizan. La consulta a GitHub no incluye datos del usuario ni de sus archivos.

Para publicar una versión: cambia `version` en `Cargo.toml`, sube el commit y ejecuta:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\publish-release.ps1 -Notas notas.md
```

## Uso

Arrastra archivos a la ventana, usa `Ctrl+O` o pásalos como argumentos: `nitela.exe video.mkv`.
Si ya hay una ventana abierta, los archivos se abren en ella.

Nitela recuerda por dónde ibas en los vídeos de más de un minuto y en los audios de más de diez,
además del volumen, el tamaño de la ventana, la salida de audio, el tamaño de los subtítulos y la
sincronía de cada archivo. Lo guarda en `%APPDATA%\Nitela\settings.json`; el historial se borra en
`••• > Abrir reciente > Borrar historial`.

| Tecla | Acción |
|---|---|
| Espacio, K | Reproducir o pausar |
| ← / → | Retroceder o avanzar 5 s (30 s con Mayús) |
| 0–9 | Saltar al 0–90 % |
| , / . | Fotograma anterior o siguiente |
| ↑ / ↓, rueda | Volumen (hasta el 130 %) |
| M | Silenciar |
| − / + | Velocidad |
| A / S | Cambiar pista de audio o subtítulos |
| G / H | Adelantar o retrasar los subtítulos 0,1 s |
| Mayús+G / Mayús+H | Adelantar o retrasar el audio 0,05 s |
| N / P | Siguiente o anterior |
| L | Lista de reproducción |
| I | Información técnica |
| F, F11, doble clic | Pantalla completa |
| Ctrl+O / Ctrl+Mayús+O / Ctrl+U | Abrir archivo, carpeta o dirección de red |

## Traducir

Todos los textos del programa y del instalador están en [`locales/es.json`](locales/es.json). De
momento solo hay español. Para añadir otro idioma:

1. Copia `es.json` con el código del idioma, por ejemplo `en.json` o `pt-BR.json`.
2. Cambia `name` por el nombre del idioma en ese mismo idioma, e `inno_setup` por su archivo de textos
   de Inno Setup: `Default.isl` para el inglés y `Languages\\….isl` para los demás.
3. Traduce los textos. Lo que va entre llaves, como `{title}`, se deja igual, pero puede cambiar de
   sitio dentro de la frase. `decimal_separator` es el separador decimal.
4. Compila. No hay que tocar el código.

La compilación falla si sobra un texto o no coinciden las llaves, y avisa si falta alguno; los que
falten se ven en español. El programa usa el idioma de Windows si está traducido y, en cuanto hay más
de uno, añade `••• > Idioma` para elegirlo. Si ninguno de los del usuario está traducido, usa el inglés
si existe y, si no, el español.

En el código, cada texto es una función del módulo `tr`: `tr::open_file()`, `tr::resumed(time)`. Para
añadir uno basta con escribirlo en `es.json`.

Quedan fuera los mensajes técnicos del motor y del sistema, el aviso de licencias
(`installer/licencias/LEEME.txt`) y los guiones de `scripts/`. En los idiomas que se escriben de
derecha a izquierda, la ventana no se invierte.

## Pruebas

`tests/codecs.rs` reproduce de principio a fin un archivo por cada combinación de códecs,
`tests/resume.rs` comprueba que cada uno continúa donde se dejó, `tests/network.rs` la reproducción por
HTTP y `tests/update.rs` la descarga de versiones nuevas. Para generar los archivos hace falta un FFmpeg con libx264, libx265, libvpx y SVT-AV1:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\make-samples.ps1 -Ffmpeg C:\ruta\ffmpeg.exe
cargo test
```

Sin la carpeta `samples`, esas pruebas se omiten.

## Estructura

- `src/mpv.rs`: enlace con la API C de libmpv.
- `src/player.rs`: estado y órdenes del reproductor.
- `src/store.rs`: ajustes e historial en disco.
- `src/instance.rs`: ventana única.
- `src/titlebar.rs`: barra de título propia y su acuerdo con Windows para mover y acoplar la ventana.
- `src/tr.rs`, `locales/`: textos e idioma en uso. `build.rs` convierte los textos en funciones.
- `src/update.rs`: búsqueda, descarga y comprobación de versiones nuevas.
- `src/video.rs`: dibujo del vídeo con OpenGL.
- `src/app.rs`, `src/widgets.rs`: interfaz.
- `src/power.rs`: evita la suspensión durante la reproducción.
- `installer/`: instalador y licencias que lo acompañan.

## Licencias de terceros

libmpv y FFmpeg se usan en una compilación LGPL, cargada como DLL independiente y sustituible. No
se incluyen en este repositorio. El instalador lleva la DLL junto con sus licencias y la referencia a
su código fuente: [mpv](https://github.com/mpv-player/mpv),
[FFmpeg](https://ffmpeg.org) y la [compilación usada](https://github.com/zhongfly/mpv-winbuild).
