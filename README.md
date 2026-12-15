# UltraStarT

*Song creator for UltraStar*

**English** · [Español](README.es.md)

**UltraStarT** turns any song into an **UltraStar** karaoke file (`.txt`). It finds the notes, the
tempo and the lyrics for you, and then lets you fix everything in a friendly note editor. It is
meant for people who have never made an UltraStar song before: start with one button, review what
it found, and save.

![The note editor with the built-in example song](docs/editor.png)

## What it does

### From audio to song
- **One-click automatic mode:** isolates the voice, removes backing vocals, finds the notes and
  tempo, recognises the lyrics and places them on the notes. You only review what is marked.
- **Voice isolation:** a fast built-in method or high-quality AI separation with **Demucs**.
- **Backing vocals and choirs:** separate the lead voice from harmonies so they don't add false notes.
- **Note and tempo detection:** pitch tracking, beat detection, automatic BPM and GAP, adjustable
  sensitivity to avoid false notes.
- **Lyrics recognition** with **Whisper**, or synced lyrics downloaded from **LRCLIB**, or tap the
  syllables to the beat yourself.
- **Start from a MIDI file**, or from an existing UltraStar `.txt`.
- **Duets** from two separate vocal tracks.

### Editor
- Piano roll with waveform, beat grid, zoom and multi-selection (drag or Ctrl+click).
- Real **undo/redo** for every change (notes, lyrics, BPM, GAP, song data).
- Plenty of help to choose the right pitch: mixer to compare the song with the note tones,
  reference tones, octave shift, the isolated voice on its own and phrase repeat.
- Tools to fix what the automatic mode got wrong: fit notes to the voice, brush eraser, join
  vibrato, phrase-by-phrase review, Whisper words, move a phrase an octave, split and join notes,
  shift the lyrics.
- **Sing along with your microphone** to check that the notes match.
- **Full-screen karaoke preview**, with the video and an adjustable video delay.

### Checks before saving
- Finds overlapping notes, empty syllables, phrases too fast to sing, bad spacing, pauses inside
  a phrase, too many golden notes… and fixes most of them automatically.
- **Spell checker** using the free LibreOffice dictionaries (downloaded when needed).
- **Difficulty estimate** (syllables per second, range, big jumps).

### Projects and library
- Each song is a project folder with the audio, video, cover and `.txt` together.
- **YouTube download** with yt-dlp (video and audio separately), converted with **ffmpeg**
  (audio MP3/AAC/Opus, video H.264/HEVC/VP9/AV1, MP4/MKV/WebM).
- **Library browser** with filters (genre, language, year, edition, missing files…), batch edit of
  tags, batch check-and-fix of many songs, and a printable **PDF songbook**.
- Reads old `.txt` files in any encoding (UTF-8, UTF-16, Windows-1252, broken accents) and saves in UTF-8.
- **Copy the finished song straight into UltraStar's songs folder.**
- Drag and drop audio, video, `.txt` or MIDI files onto the window.

### Comfort
- Interface in **Spanish, English, Portuguese, French, German and Italian**.
- Six colour themes: dark, light, neon, ocean, sunset and high contrast.
- Built-in user manual and a short guided tour the first time.
- Tells you when a new version is available.
- An example song (the traditional «Asturias, patria querida», public domain) to try everything
  without any file of your own.

## Download

Every change is built automatically for **Linux, Windows and macOS** (the *Actions* tab).
Published versions (tags `v…`) are on the **Releases** page:

| System | File | How to open |
|---|---|---|
| Linux | `UltraStarT-…-x86_64.AppImage` | Make it executable (`chmod +x`) and open it. |
| Windows | `UltraStarT-…-Windows-x64.zip` | Unzip and open `UltraStarT.exe`. |
| macOS | `UltraStarT-…-macOS.dmg` (Apple Silicon and Intel) | Drag the app to Applications. It is not signed by Apple, so the first time right-click → *Open*. |

### Extra tools
The app installs these itself from the **Tools** menu, inside its own folder and without
administrator rights:

- **ffmpeg** (~80 MB) to convert video and audio.
- **yt-dlp** (~35 MB) to download from YouTube.
- **Demucs, Whisper and the choir separator** (several GB) for AI voice separation and lyrics.

On Linux, sound plays through PipeWire, PulseAudio or ALSA (`pw-play`, `paplay`, `aplay`) or `ffplay`.

### Where it keeps its files
| | Settings | Data (tools, dictionaries) |
|---|---|---|
| Linux | `~/.config/ultrastar-creador` | `~/.local/share/ultrastar-creador` |
| Windows | `%APPDATA%\ultrastar-creador` | `%LOCALAPPDATA%\ultrastar-creador` |
| macOS | `~/Library/Application Support/ultrastar-creador` | same |

## Troubleshooting
- **The window doesn't open** (some virtual machines or Wine): start it with
  `ULTRASTART_RENDERER=glow` or `ULTRASTART_RENDERER=wgpu` to change how it draws.
- **No sound:** check the *Song* volume in the bottom bar or in the mixer.
- **All notes are shifted in time:** check the GAP, or the BPM if they drift apart little by little.
- **Tempo is double or half:** use *Tap the beat* or set a fixed tempo and analyse again.
- **Notes an octave too high or low:** select them and use *+1 octave* / *−1 octave*.
- **YouTube doesn't download:** in *Tools → AI tools* press *Update yt-dlp*. The same window updates ffmpeg, Demucs and Whisper.

## Building from source

You need [Rust](https://rustup.rs) (stable).

```sh
cargo build --release
```

The program ends up in `target/release/`. On Debian/Ubuntu you also need:

```sh
sudo apt install libxkbcommon-dev libwayland-dev libxcb-render0-dev libxcb-shape0-dev \
  libxcb-xfixes0-dev libgl1-mesa-dev libasound2-dev libgtk-3-dev pkg-config
```

Run the tests with `cargo test`. Packaging scripts for the AppImage and the macOS `.dmg` are in
`packaging/`; the GitHub Actions workflow is in `.github/workflows/build.yml`.

## Contributing

Bug reports, ideas and pull requests are welcome in the *Issues* tab. When reporting a problem,
please say your system, the app version (menu *View → Check for a new version now*) and, if possible, attach the `.txt`.

## License

UltraStarT is free software under the [MIT license](LICENSE).

It uses these third-party libraries, each with its own license: egui/eframe, image, rustfft, rfd,
serde_json and cpal (MIT or Apache-2.0), and Symphonia (MPL-2.0). Tools installed separately
(ffmpeg, yt-dlp, Demucs, Whisper) and the LibreOffice dictionaries downloaded for the spell checker
have their own licenses and are not part of this program.

## Notices

- **Independent project.** UltraStarT is not affiliated with or endorsed by UltraStar Deluxe,
  Vocaluxe, Performous or their authors. The name «UltraStar» only says which karaoke programs the
  songs it makes work with.
- **Song rights.** Music, lyrics, videos and covers have their own copyright. Use them only when you
  have permission, and respect the terms of the sites you download them from (for example YouTube).
- **No warranty.** Provided as is, without warranty of any kind, as the MIT license says.
