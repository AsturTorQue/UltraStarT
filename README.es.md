# UltraStarT

*Creador de canciones para UltraStar*

[English](README.md) · **Español**

**UltraStarT** convierte cualquier canción en un archivo de karaoke **UltraStar** (`.txt`). Saca
las notas, el ritmo y la letra por ti, y luego te deja corregirlo todo en un editor de notas
cómodo. Está pensado para quien nunca ha hecho una canción de UltraStar: empieza con un botón,
revisa lo que ha encontrado y guarda.

![El editor de notas con la canción de ejemplo](docs/editor.png)

## Qué hace

### Del audio a la canción
- **Modo automático con un clic:** aísla la voz, quita los coros, saca las notas y el ritmo,
  reconoce la letra y la coloca en las notas. Solo tienes que revisar lo marcado.
- **Aislar la voz:** método rápido integrado o separación con IA de alta calidad con **Demucs**.
- **Coros y voces de fondo:** separa la voz principal de las armonías para que no metan notas falsas.
- **Detección de notas y ritmo:** seguimiento del tono, detección de pulsos, BPM y GAP automáticos,
  sensibilidad ajustable para evitar notas falsas.
- **Reconocimiento de la letra** con **Whisper**, letra sincronizada descargada de **LRCLIB**, o
  marca tú las sílabas al ritmo.
- **Partir de un MIDI** o de un `.txt` de UltraStar ya hecho.
- **Duetos** a partir de dos pistas de voz separadas.

### Editor
- Rollo de piano con forma de onda, rejilla de pulsos, zoom y selección múltiple (arrastrar o Ctrl+clic).
- **Deshacer y rehacer** de verdad para cualquier cambio (notas, letra, BPM, GAP, datos de la canción).
- Muchas ayudas para elegir el tono correcto: mezclador para comparar la canción con el tono de
  las notas, tono de referencia, cambio de octava, la voz aislada sola y repetir una frase.
- Herramientas para arreglar lo que sacó el modo automático: ajustar las notas a la voz, pincel
  borrador, unir vibratos, revisión frase a frase, palabras de Whisper, mover una frase de octava,
  partir y unir notas, desplazar la letra.
- **Canta con el micrófono** para comprobar que las notas coinciden.
- **Vista previa de karaoke a pantalla completa**, con el vídeo y su retraso ajustable.

### Comprobaciones antes de guardar
- Encuentra notas solapadas, sílabas vacías, frases demasiado rápidas para cantarlas, espacios mal
  puestos, pausas dentro de una frase, demasiadas notas doradas… y arregla casi todo solo.
- **Corrector ortográfico** con los diccionarios libres de LibreOffice (se descargan si hacen falta).
- **Medida de dificultad** (sílabas por segundo, rango, saltos grandes).

### Proyectos y biblioteca
- Cada canción es una carpeta de proyecto con el audio, el vídeo, la portada y el `.txt` juntos.
- **Descarga de YouTube** con yt-dlp (vídeo y audio por separado), convertidos con **ffmpeg**
  (audio MP3/AAC/Opus, vídeo H.264/HEVC/VP9/AV1, MP4/MKV/WebM).
- **Biblioteca** con filtros (género, idioma, año, edición, archivos que faltan…), cambio de datos
  en grupo, revisión y arreglo de muchas canciones a la vez y **cancionero en PDF** para imprimir.
- Lee `.txt` antiguos con cualquier codificación (UTF-8, UTF-16, Windows-1252, tildes rotas) y guarda en UTF-8.
- **Copia la canción terminada directamente a la carpeta de canciones de UltraStar.**
- Arrastra y suelta audio, vídeo, `.txt` o MIDI sobre la ventana.

### Comodidad
- Interfaz en **español, inglés, portugués, francés, alemán e italiano**.
- Seis temas de color: oscuro, claro, neón, océano, atardecer y alto contraste.
- Manual de uso integrado y un recorrido guiado corto la primera vez.
- Avisa cuando hay una versión nueva.
- Canción de ejemplo (la tradicional «Asturias, patria querida», de dominio público) para probarlo
  todo sin tener ningún archivo propio.

## Descargas

Cada cambio se compila solo para **Linux, Windows y macOS** (pestaña *Actions*).
Las versiones publicadas (etiquetas `v…`) están en **Releases**:

| Sistema | Archivo | Cómo abrirlo |
|---|---|---|
| Linux | `UltraStarT-…-x86_64.AppImage` | Dale permiso de ejecución (`chmod +x`) y ábrelo. |
| Windows | `UltraStarT-…-Windows-x64.zip` | Descomprime y abre `UltraStarT.exe`. |
| macOS | `UltraStarT-…-macOS.dmg` (Apple Silicon e Intel) | Arrastra la app a Aplicaciones. No está firmada por Apple, así que la primera vez: clic derecho → *Abrir*. |

### Herramientas adicionales
La propia app las instala desde el menú **Herramientas**, dentro de su carpeta y sin permisos de
administrador:

- **ffmpeg** (unos 80 MB) para convertir vídeo y audio.
- **yt-dlp** (unos 35 MB) para descargar de YouTube.
- **Demucs, Whisper y el separador de coros** (varios GB) para separar la voz con IA y reconocer la letra.

En Linux el sonido sale por PipeWire, PulseAudio o ALSA (`pw-play`, `paplay`, `aplay`) o por `ffplay`.

### Dónde guarda sus archivos
| | Ajustes | Datos (herramientas, diccionarios) |
|---|---|---|
| Linux | `~/.config/ultrastar-creador` | `~/.local/share/ultrastar-creador` |
| Windows | `%APPDATA%\ultrastar-creador` | `%LOCALAPPDATA%\ultrastar-creador` |
| macOS | `~/Library/Application Support/ultrastar-creador` | la misma |

## Problemas frecuentes
- **La ventana no se abre** (algunas máquinas virtuales o Wine): arranca con
  `ULTRASTART_RENDERER=glow` o `ULTRASTART_RENDERER=wgpu` para cambiar la forma de dibujar.
- **No se oye nada:** revisa el volumen de *Canción* en la barra de abajo o en el mezclador.
- **Todas las notas están desplazadas:** revisa el GAP, o el BPM si se van separando poco a poco.
- **El tempo sale al doble o a la mitad:** usa *Tocar el ritmo* o pon un tempo fijo y vuelve a analizar.
- **Notas una octava arriba o abajo:** selecciónalas y usa *+1 octava* / *−1 octava*.
- **YouTube no descarga:** en *Herramientas → Herramientas de IA* pulsa *Actualizar yt-dlp*. En esa ventana también se actualizan ffmpeg, Demucs y Whisper.

## Compilar a mano

Necesitas [Rust](https://rustup.rs) (estable).

```sh
cargo build --release
```

El programa queda en `target/release/`. En Debian/Ubuntu además necesitas:

```sh
sudo apt install libxkbcommon-dev libwayland-dev libxcb-render0-dev libxcb-shape0-dev \
  libxcb-xfixes0-dev libgl1-mesa-dev libasound2-dev libgtk-3-dev pkg-config
```

Las pruebas se lanzan con `cargo test`. Los scripts para crear el AppImage y el `.dmg` de macOS
están en `packaging/`, y la compilación automática de GitHub en `.github/workflows/build.yml`.

## Colaborar

Los fallos, ideas y *pull requests* son bienvenidos en la pestaña *Issues*. Si avisas de un
problema, di tu sistema, la versión de la app (menú *Ver → Buscar versión nueva ahora*) y, si
puedes, adjunta el `.txt`.

## Licencia

UltraStarT es software libre con licencia [MIT](LICENSE).

Usa estas bibliotecas de terceros, cada una con su licencia: egui/eframe, image, rustfft, rfd,
serde_json y cpal (MIT o Apache-2.0), y Symphonia (MPL-2.0). Las herramientas que se instalan
aparte (ffmpeg, yt-dlp, Demucs, Whisper) y los diccionarios de LibreOffice que se descargan para
el corrector tienen sus propias licencias y no forman parte de este programa.

## Avisos

- **Proyecto independiente.** UltraStarT no está relacionado con UltraStar Deluxe, Vocaluxe,
  Performous ni sus autores, ni lo respaldan. El nombre «UltraStar» solo indica con qué programas de
  karaoke son compatibles las canciones que crea.
- **Derechos de las canciones.** La música, las letras, los vídeos y las portadas tienen sus propios
  derechos de autor. Úsalos solo cuando tengas permiso y respeta las condiciones de las páginas de
  donde los descargues (por ejemplo YouTube).
- **Sin garantía.** Se ofrece tal cual, sin garantías de ningún tipo, como dice la licencia MIT.
