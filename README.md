# UltraStarT

Crea canciones de karaoke **UltraStar** (.txt) a partir de cualquier audio: saca los tonos, el ritmo y la letra, y te deja corregirlo todo en un editor cómodo.

- Aísla la voz (integrado o con Demucs) y separa coros.
- Detecta notas y ritmo, y reconoce la letra con Whisper.
- Descarga de YouTube con yt-dlp y convierte vídeo/audio con ffmpeg.
- Editor de notas con deshacer/rehacer, comprobaciones, GAP automático, duetos, MIDI, micrófono y vista previa.
- Letra sincronizada de LRCLIB, corrector ortográfico y medida de dificultad.
- Biblioteca con filtros, cambio de datos en grupo y cancionero en PDF; lee .txt antiguos con cualquier codificación.
- Interfaz en español, inglés, portugués, francés, alemán e italiano, con manual integrado.

## Descargas

Cada cambio se compila solo para **Linux, Windows y macOS** (pestaña *Actions*).
Las versiones publicadas (etiquetas `v…`) aparecen en *Releases*:

- **Linux:** `UltraStarT-…-x86_64.AppImage`. Dale permiso de ejecución y ábrelo.
- **Windows:** `UltraStarT-…-Windows-x64.zip`. Descomprime y abre `UltraStarT.exe`.
- **macOS:** `UltraStarT-…-macOS.dmg` (Apple Silicon e Intel). Arrastra la app a Aplicaciones.
  Como no está firmada por Apple, la primera vez ábrela con clic derecho → *Abrir*.

Si la ventana no se abre (algunas máquinas virtuales o Wine), prueba a arrancar con
`ULTRASTART_RENDERER=glow` o `ULTRASTART_RENDERER=wgpu` para cambiar la forma de dibujar.

## Compilar a mano

Necesitas [Rust](https://rustup.rs):

```
cargo build --release
```

El programa queda en `target/release/`.

## Licencia

UltraStarT es software libre con licencia [MIT](LICENSE).

Usa estas bibliotecas de terceros, cada una con su licencia: egui/eframe, image, rustfft, rfd,
serde_json y cpal (MIT o Apache-2.0), y Symphonia (MPL-2.0). Las herramientas que se instalan
aparte (ffmpeg, yt-dlp, Demucs, Whisper) y los diccionarios de LibreOffice que se descargan
para el corrector tienen sus propias licencias y no forman parte de este programa.
