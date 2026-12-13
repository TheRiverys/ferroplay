# FerroPlay

Reproductor de vídeo y audio para Windows, escrito en Rust. La interfaz es propia (egui) y la
reproducción la hace [libmpv](https://mpv.io), que decodifica con FFmpeg y usa la tarjeta gráfica
cuando puede.

## Formatos

| | Comprobados con `cargo test` | Compatibles a través de FFmpeg, sin prueba propia |
|---|---|---|
| Vídeo | H.264 (8 y 10 bits), H.265 (SDR y HDR10), AV1, VP8, VP9, MPEG-2, MPEG-4/Xvid, WMV2, ProRes, MJPEG, FLV1 | VC-1, MPEG-1, Theora, DNxHD y otros |
| Audio | AAC, MP3, MP2, Opus, Vorbis, FLAC, ALAC, PCM, AC-3, E-AC-3, DTS, TrueHD, WMA | DTS-HD, APE, WavPack y otros |
| Contenedores | MP4, MKV, WebM, MOV, AVI, TS, MPG, WMV, FLV, M4A, OGG, WAV | M2TS, VOB, 3GP, MXF y otros |
| Subtítulos | SRT, ASS | SSA, VTT, PGS, VobSub |

Limitaciones:

- No reproduce contenido protegido con DRM ni Blu-ray cifrados.
- El vídeo HDR se convierte a SDR.
- Dolby Atmos y DTS:X suenan como multicanal normal.

## Compilar

Requiere Windows 11 x64, [Rust](https://rustup.rs) y las herramientas de C++ de Visual Studio.

```powershell
powershell -ExecutionPolicy Bypass -File scripts\get-libmpv.ps1
cargo build --release
```

El primer comando descarga libmpv (28 MB) y comprueba su SHA-256. Si esa versión ya no está
publicada, pasa otra con `-Url` y `-Sha256`.

Para llevar el reproductor a otro sitio, copia juntos `ferroplay.exe` y `libmpv-2.dll`, que quedan
en `target\release`.

## Uso

Arrastra archivos a la ventana, usa `Ctrl+O` o pásalos como argumentos: `ferroplay.exe video.mkv`.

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
| N / P | Siguiente o anterior |
| L | Lista de reproducción |
| I | Información técnica |
| F, F11, doble clic | Pantalla completa |
| Ctrl+O / Ctrl+Mayús+O / Ctrl+U | Abrir archivo, carpeta o dirección de red |

## Pruebas

`tests/codecs.rs` reproduce de principio a fin un archivo por cada combinación de códecs. Para
generarlos hace falta un FFmpeg con libx264, libx265, libvpx y SVT-AV1:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\make-samples.ps1 -Ffmpeg C:\ruta\ffmpeg.exe
cargo test
```

Sin la carpeta `samples`, esa prueba se omite.

## Estructura

- `src/mpv.rs`: enlace con la API C de libmpv.
- `src/player.rs`: estado y órdenes del reproductor.
- `src/video.rs`: dibujo del vídeo con OpenGL.
- `src/app.rs`, `src/widgets.rs`: interfaz.
- `src/power.rs`: evita la suspensión durante la reproducción.

## Licencias de terceros

libmpv y FFmpeg se usan en una compilación LGPL, cargada como DLL independiente y sustituible. No
se incluyen en este repositorio. Si distribuyes la DLL, acompáñala de su licencia y de la
referencia a su código fuente: [mpv](https://github.com/mpv-player/mpv),
[FFmpeg](https://ffmpeg.org) y la [compilación usada](https://github.com/zhongfly/mpv-winbuild).
