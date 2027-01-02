# UltraStarT

*Song creator for UltraStar*

**English** · [Español](README.es.md)

> **An independent, unofficial program**, compatible with the UltraStar song format. It is not part
> of the UltraStar, UltraStar Deluxe or UltraStar WorldParty projects, and is not affiliated with or endorsed by them or
> their authors (see [Notices](#notices)).

**UltraStarT** turns any song into an **UltraStar** karaoke file (`.txt`). It finds the notes, the
tempo and the lyrics for you, and then lets you fix everything in a friendly note editor. It is
meant for people who have never made an UltraStar song before: start with one button, review what
it found, and save.

Although its goal is creating and editing songs, **it is also a karaoke game in its own right**: up
to 6 players, each with their own microphone and colour, sing at the same time and compete for the
score. The **🎮 Game mode** button on the start screen lets you pick songs and players and just sing,
without going through the editor. And **🎓 Voice training** helps you get to know your voice and
practise with exercises.

> **About the AI:** it helps enormously with the creation work (isolating the voice, finding the
> notes, the tempo and the lyrics), but **it is far from infallible**. Always test the song by
> singing it and fix it before uploading it to any online song-sharing platform.

![The note editor with the built-in example song](docs/en/editor.png)

## First steps

1. **Download it** from [Releases](#download) and open it: there is nothing to install.
2. **Set up the program.** The first time it offers the free programs that help it (ffmpeg, the AIs and yt-dlp),
   each with its own button. You can go on without them and install them whenever you like.
3. **Take the guided tour**, which shows each part, or skip it: it can be repeated from **Help**.
4. **Make a song:** choose **«✨ Everything automatic»** on the start screen and open an audio file, a video or a
   YouTube link. Just looking around? Press **«Try the sample»**.
5. **Review** what it found (**J** key), save, and **sing it** in **🎮 Game mode**.

The manual (F1) explains it calmly in *Your first song, step by step*.

## Screenshots

*Taken with the program just installed and its default options, with nothing customised.*

| | |
|:---:|:---:|
| ![Set up the program](docs/en/setup.png) | ![Guided tour](docs/en/tour.png) |
| **The first time:** which free programs are worth installing | **Guided tour:** what everything is, and try it on the spot |
| ![Start screen](docs/en/home.png) | ![User manual with search](docs/en/manual.png) |
| **Start:** make a song or go and sing | **User manual** with search, your first song step by step and tips for beginners |
| ![Game mode: songs to choose from](docs/en/game.png) | ![Kiosk mode](docs/en/kiosk.png) |
| **Game mode:** songs, players and difficulty | **Kiosk mode:** cover grid, preview and details of each song |
| ![Singing: one player](docs/en/sing.png) | ![Singing: two players, one lane each](docs/en/sing2.png) |
| **Singing:** notes light up when you hit them and the lyrics are coloured | **With two players:** a lane and a score for each one |
| ![Singing screen look](docs/en/look.png) | ![Separate instruments](docs/en/stems.png) |
| **Screen look:** everything you can change later | **Separate instruments:** voice, drums, bass, guitar… into separate files |
| ![Voice training: the test](docs/en/voice.png) | ![Voice training: an exercise](docs/en/train.png) |
| **Voice training:** your range, breath, steadiness and tuning | **Exercises** scored note by note |

*The songs in the screenshots are made up and their covers generated for the example; the one in the editor and
being sung is «Asturias, patria querida», a traditional song, with a synthetic voice. In «Separate instruments»
the AI is already installed, and the «Voice training» results are sample ones.*

### How it comes

| | When you first open it | Where to change it |
|---|---|---|
| Language | Your system's on Linux; Spanish on Windows and macOS | ⚙ Preferencias → *Idioma* (`Ctrl+,`) |
| Interface size | Automatic, to suit your screen | Preferences |
| Theme | Neon | Preferences |
| Mode | Advanced (every tool) | *Simple / Advanced*, in the top bar |
| When opening an audio | «✋ Nothing, I'll do it» | Start screen |
| AIs | None installed; the built-in methods are used | Help → *Set up the program* |
| YouTube downloads | H.264 video up to 1080p in MP4, and MP3 audio | *Formats*, on the start screen |
| Game | One player, Normal difficulty, from the beginning of the song | Game mode |
| Singing screen | One lane per player, lyrics at 125 % (170 % in the kiosk) | Game mode → *Screen look* |

To go back to this: **File → 👤 Export or import the profile…** → restore the default settings.

## What it does

### From audio to song
- **One-click automatic mode:** isolates the voice, removes backing vocals, finds the notes and
  tempo, recognises the lyrics and places them on the notes. Before starting it shows a «What it
  will use» summary (each item with its «change» button); afterwards you only review what is marked.
- **Simple and Advanced mode:** simple shows only the essentials; advanced shows every setting.
- **Voice isolation:** a fast built-in method or high-quality AI, choosing between **Demucs**
  (balanced, best quality or alternative) and **RoFormer** (the cleanest voice, fewer instrument
  leftovers). You can listen to the voice alone and save it.
- **Backing vocals and choirs:** separate the lead voice from harmonies, with a built-in method or
  an AI karaoke model, so they don't add false notes. The backing vocals can be heard, saved and
  mixed separately.
- **Pitch detection:** built-in (fast) or AI: **CREPE** (tiny or full) or **RMVPE** (trained on
  singing, copes well with leftover music).
- **Tempo:** beat detection, automatic BPM and GAP, adjustable resolution (down to 32nd notes),
  fixed tempo or «tap the beat». When analysing a song that already has notes you can **keep its BPM
  and GAP**.
- **Lyrics recognition** with **Whisper** or **WhisperX** (exact time of each word), synced lyrics
  downloaded from **LRCLIB**, or tap the syllables to the beat yourself. **«Fit the words to the
  voice»** moves phrases that recognition put in the wrong place to where they are really sung
  (and can be undone).
- **Replace the audio** of a project with another version: if it is the same recording it finds how
  much it has shifted and moves the notes, GAP and lyrics. If it is **another version** (a cover, the
  original, another speed or key), **«🎤 Fit the notes to the voice»** listens to what is sung and
  finds the GAP, BPM and transposition at which your notes fit.
- **Start from a MIDI file**, or from an existing UltraStar `.txt`.
- **Duets** from two separate vocal tracks.
- **Transcribe audio to text:** get the lyrics of any audio without creating a project.

### Editor
- Piano roll with waveform, beat grid, zoom and multi-selection (drag or Ctrl+click). With **Shift
  while dragging**, notes move in a straight line (only in time or only in pitch), with a guide line.
- **🔎 Quick review** (J, H, U keys): jumps from one suspicious spot to the next, fixes it or accepts it.
- **🎯 Final check** phrase by phrase: does the voice match the pitches? Each phrase says whether it
  fits, can be heard with the voice or as A/B, have its pitch recalculated and, if it is sung earlier
  or later, **«↔ Move the phrase»** puts it in place.
- Real **undo/redo** for every change (notes, lyrics, BPM, GAP, song data).
- **Folding side panels** (F7 the left one, F8 the right one, or the arrow on their edge) to leave more
  room for the map; next time they open the way you left them.
- The map can **follow playback** page by page or continuously, or stay still.
- **Compare note and audio:** graph of the voice's pitch over the notes, a pitch check that marks
  doubtful notes to review one by one (and remembers the ones already reviewed), and adjustable
  tolerance.
- Plenty of help to choose the right pitch: mixer to compare the song with the note tones, human
  voice sounds and several instruments, reference tones, octave shift, the isolated voice on its
  own, phrase repeat and slower or faster **playback speed**.
- **Metronome** that clicks at the song's real tempo even when the file's BPM is multiplied.
- Tools to fix what the automatic mode got wrong: fit notes to the voice, false-note cleanup,
  brush eraser, join vibrato, phrase-by-phrase review, Whisper words, move a phrase an octave,
  split and join notes, shift the lyrics.
- **Sing along with your microphone** (choose which one) to check that the notes match, with a
  **test score**.
- **Full-screen karaoke preview**, with the video and an adjustable video delay. The syllable being
  sung **grows and shrinks back** over the note (melismas too); it can be turned off.
- Long songs (30 minutes or more) start playing at once: they are prepared in pieces while playing,
  without gaps or drift. Songs under 5 minutes are prepared whole.
- **⊟ Map in two views** (top and bottom), each with its own place and zoom, to see a chorus and its
  repeat at the same time; with 📌 a view stays still. Clicking a line in the lyrics box jumps the
  map to that phrase.
- **🔁 Clone a block:** copies a chorus you have already fixed (notes, pitches, lyrics and phrase
  ends) onto the other places where it repeats; it finds the places with the same lyrics by itself
  and can be undone.
- **Paste wherever you want:** click an empty spot of the map (even far away or in the other view)
  and Ctrl+V puts the notes right there. When selecting with a box, the map scrolls by itself if you
  reach the edge.
- **Half-done lyrics:** lines in the lyrics box that don't match their notes yet stay marked and are
  saved so you can finish them later. **✂‿ Split and join sinalefas** splits the lyrics into
  syllables and joins with «_» the words sung on a single note.
- **👻 Ghost instruments:** draws the pitch of the bass, guitar, piano… on the map as a faint line,
  to see whether part of the voice ended up in an instrument.

### Game mode (karaoke)
- **Pick the songs** from your library, from the UltraStar songs folder on your computer (found
  automatically) or any folder, or add loose `.txt` files. Works with lists of thousands of songs,
  with search, «3 at random», shuffle and reordering.
- **Random, but on your terms:** only in Spanish, only in English, from the 80s, from 1995 to 2005, of
  one genre, duets, favourites, not sung yet… They apply to «3 at random», «Surprise me» and the party.
- **One song or a whole list:** click a song and sing just that one, or queue several with «+» and
  sing them in a row.
- **Listen to 30 seconds** of each song before choosing it: its `#PREVIEWSTART`, its medley (usually
  the chorus) or, if it has neither, a piece after the first third.
- **1 to 6 players**, each with their own name, microphone and colour, all together under the number
  of players (new ones get a free microphone). In duets each one picks which singer they do. Whoever
  you remove is remembered and comes back with one click.
- **Shared notes or one lane per player**, like UltraStar: in duets each player sees their singer's
  notes.
- **Five difficulty levels:** Easy, Normal and Hard decide how much is forgiven (the closer you sing
  to the note, the more points), in any octave. Up to 10000 points per song, golden notes count
  double and rap notes score by rhythm.
  - **Strict:** like Hard, but also in the same octave as the song's voice. The program works it out by
    listening to the song, even if the `.txt` is written in another one, and tells you on screen when
    to go up or down an octave.
  - **Sandbox:** the pitch doesn't matter and only singing in time counts; great for kids (no records
    or medals).
- **Start from the very beginning or just before the singing** (skipping the intro, with a few seconds
  to get ready), and the note beeps as a guide if you want them.
- **⚡ Short songs:** just the chorus of each song (its medley or about 40 seconds), for quick rounds.
- **🔥 Duel:** two players face to face, each on their own lane, with a live scoreboard that leans
  towards whoever is winning.
- **🎵 Just listen:** the whole list plays with its lyrics and video, without microphones or scores.
- **🎤 Pass the mic:** one microphone for several people, one phrase each; the screen says whose turn
  it is.
- **🎓 Practice mode:** the song plays slower without changing the pitch, R loops the phrase and you
  see which note to sing.
- **🙈 Blind lyrics:** some phrases are sung from memory, with extra points if you get them right.
- **⏭ Non-stop:** the next song on the list starts by itself.
- **🏅 Medals** for each player (first song, streaks, golden notes, high scores, marathon…), kept
  from one session to the next.
- **Made for the living-room TV:** the lyrics and scores grow with the screen size, scores sit in
  easy-to-read boxes (with adjustable size) and, if the window doesn't fit the screen, it adjusts
  itself.
- **Warning before the lyrics:** after a pause, a 3-2-1 countdown tells you the singing is coming back.
- **Effects:** sparks where the voice hits the note, a flash when a note is nailed (rays on golden ones)
  and a rating after each phrase (“Perfect!”, “Great!”…) with the 🔥 streak of notes in a row.
- Game **volume** and **settings for each microphone:** gain, sensitivity and a test with a level
  meter and the note it hears.
- After each song, **scores and running totals**, with «Next», «Repeat» or back to choosing (also
  with Esc).
- **Screen look to your taste:** how dark the video is, more or less transparent notes, lyrics size
  (up to 250 %) and position, shadow, outline or dark band behind them, colour of the sung part,
  lyric effects (grow, bounce, glow, lines fading in, the sung line sliding in, capitals), dim notes
  that light up as you sing them and the size of the scores. Kiosk mode has its own lyrics size.
  Also used by the editor's preview.
- **Kiosk mode** in full screen: the songs in a grid with their covers; stopping on one plays its
  piece and shows its video, with a details card (year, language, length, BPM, notes, range,
  speed, times sung and record…). Works with keyboard, mouse or **a game controller** (Xbox,
  PlayStation or generic), and every option is in its menus:
  - **Order and group** by artist, title, year (by decade), genre, language, edition, most sung,
    sung recently or **last added**.
  - **Filter the grid:** only songs in one or several languages, from some years, of a genre, duets,
    with video, favourites (★), not sung yet or added lately.
  - **🔲 A grid to your taste:** how many covers per row (also with − and + or Ctrl + wheel), the
    spacing, what is shown on them, and the song's panel normal, narrow or hidden.
  - **It adapts to the screen:** on a TV with high Windows scaling everything adjusts itself to fit
    (change it with Ctrl + and Ctrl −).
  - **Request queue:** everyone writes their name when adding their song and the screen calls
    «Your turn, Marta!».
  - High-contrast menus fully usable with the controller, including the players' **names and
    microphones**.
  - **▶ Sing now** or **🎵 Just listen** to a single song without adding it to the list.
  - **Volume** always at hand, which also changes the preview while it plays, and leave with Esc (it
    asks first).
  - **🎲 Surprise me:** picks a song at random with a spinning wheel of covers.
  - **🏆 Records:** the most sung songs and each one's best score (who, when and on which
    difficulty).
  - **🎈 Party mode:** 2 to 4 teams and several rounds (random songs or the list); each team gets
    its players' average and the team that wins most rounds wins. With «taking turns» one player of
    each team sings each round, for many players and few microphones.
  - **Screen saver:** when nobody touches anything, it shows songs full screen with their cover,
    video and music.

### Voice training (Tools → 🎓 Voice training)
- **Voice test** in four steps: which notes you reach, your approximate voice type, how long your
  breath lasts, and how steady and in tune you sing.
- **Scored exercises** adapted to your voice: breath control, long note, five notes, arpeggio, scale,
  leaps, agility and repeating by ear; one by one or in a session of about 5 minutes.
- **Songs for your voice:** your library sorted by how well each one suits you.
- **Tuner and piano**, your **progress** for each player and **tips** to look after your voice.

### Checks before saving
- Finds overlapping notes, empty syllables, phrases too fast to sing, bad spacing, pauses inside
  a phrase, too many golden notes… and fixes most of them automatically.
- **Spell checker** using the free LibreOffice dictionaries (downloaded when needed).
- **Difficulty estimate** (syllables per second, range, big jumps).

### Projects and library
- Each song is a project folder with the audio, video, cover and `.txt` together.
- **YouTube download** with yt-dlp (video and audio separately, with browser cookies and PO Token
  when YouTube asks), converted with **ffmpeg** (audio MP3/AAC/Opus, video H.264/HEVC/VP9/AV1,
  MP4/MKV/WebM).
- **Recent projects** on the start screen and a **library browser** with search, sorting (artist, title,
  last added…) and filters (genre, language, year, edition, missing files…), batch edit of
  tags, batch check-and-fix of many songs, delete to the trash, and a printable **PDF songbook**.
- Reads old `.txt` files in any encoding (UTF-8, UTF-16, Windows-1252, broken accents) and saves in UTF-8.
- **Copy the finished song straight into UltraStar's songs folder.**
- Drag and drop audio, video, `.txt` or MIDI files onto the window.

### Separate instruments (Tools → 🎸 Separate instruments)
- Splits any song, with AI and on your computer, into **voice, drums, bass and the rest** (plus
  **guitar and piano** with the 6-track model), or voice and accompaniment with **RoFormer**, each
  part in its own file.
- Advanced options: model (Demucs normal, fine-tuned, 6 tracks, MDX or RoFormer), also split the
  **lead voice from the backing vocals**, make a **mix «without drums», «without voice»…**, format
  **WAV (16, 24 or 32-bit), FLAC or MP3**, quality, passes, overlap, output folder and processor
  (automatic, CPU or GPU; if the GPU runs out of memory it carries on with the CPU).
- The original file is never touched: a «<name> - Pistas» folder is created next to it.

### Song manager (Tools → Song manager)
- A table of your whole UltraStar collection: which files each song has, language, edition, genre,
  year, a **0–100 quality mark** from the app's checks, the **audio and video format** (codec,
  picture size and kbps) and what is wrong with it.
- **About 30 batch tasks** (UTF-8, tidy tags, fill in from the audio's ID3 tags, rename to
  «Artist - Title», fix the GAP and BPM, medley, line breaks…); **saved task sets**; every batch
  keeps copies and can be **undone**, with a log you can open in a text editor.
- Change one field (language, edition…) on many songs at once, or from the right-click menu.
- Finds **repeated songs**, audio shorter than its notes and low-quality audio.
- **Lowercase extensions** (`.MP3`, `.JPG`, `.AVI` → `.mp3`, `.jpg`, `.avi`) in the `.txt` and on
  disk, so songs work the same on Windows, Linux, macOS and Android.
- **Suggested cover**: when a song has no cover and its folder has a picture that may be it, it
  offers it and sets it with one click (or in a batch).
- **Playlists** (`.upl`), a **📊 figures** tab (by language, genre and decade) and **export to
  Excel (CSV)**.

### Comfort
- Interface in **Spanish, English, Portuguese, French, German and Italian**.
- **⬇ Set up the program:** the first time it offers to install ffmpeg (for Game mode), the local AIs
  (for the editor) and yt-dlp (for downloads), each with one button. It is always in the **Help** menu.
- Menus ordered by what you do: **File** (start, open, save, this song, profile), **Edit** (with the
  submenus *Notes and voice*, *Clean up and fix notes*, *Phrases and golden notes* and *Duet*; what
  can't be used without a song is greyed out), **Tools**, **View** and **Help**.
- **✖ Close the song** (or the ✖ next to its name at the top): takes it out of the editor without
  deleting its files, asking first if there are unsaved changes. If you go to the start screen,
  **click the song's name** at the top to go back to the editor.
- **Your work isn't lost:** it also asks before opening another song, and if the program closes
  unexpectedly, next time it offers to **recover the changes**.
- **Tools open in separate windows**, with their sections in a column, that you can move outside the main one and make as big as you
  like (can be turned off in Preferences). If one was already open and covered, choosing it again in
  the menu **brings it to the front**. In small windows the bars wrap onto several rows instead
  of being cut off, and Game mode scrolls.
- **👤 Export or import the profile** (`.ustperfil`): your settings, Game mode statistics,
  voice progress, spell-checker words, verses and recent projects in a single file, as a backup or to move them to
  another computer. Before importing it keeps a copy of the profile you had. You can also
  **restore the default settings** there.
- **Preferences** window (`Ctrl+,`): language, theme, **interface size**, map lyrics size,
  Simple/Advanced mode, follow playback, **note names** (automatic, Do-Re-Mi, C-D-E or German) and more.
- **Audio and video converter** (Tools menu): ready-made formats or custom ones (MP4, MKV, WebM,
  MOV, MP3, OGG, Opus, FLAC…; H.264, HEVC, AV1, VP9; quality or bitrate, resolution, 10-bit),
  on the **CPU or the GPU** (NVIDIA, Intel, AMD, VA-API, Apple — only the ones that work on your
  computer are offered), with trimming, **loudness levelling** and audio/subtitle track choice.
  It always makes a copy and never overwrites anything.
- Microphones (in Game mode or straight from **Tools → Set up microphones**): each player can use
  **one side of a stereo input**, so the two microphones of a
  SingStar-style USB adapter work as two players; test all of them at once with a live meter each.
  If the input arrives in mono (both sides the same) it warns you and explains how to change it; on
  Windows, with a button that opens its recording settings. It also warns you if one of the sides
  receives nothing.
- Six colour themes: neon (the default), dark, light, ocean, sunset and high contrast.
- Built-in user manual (F1), with search: **your first song step by step**, **tips and tricks for
  beginners**, a chapter explaining **how UltraStar and the `.txt` files work**,
  another on **recommended ways to work** (creating a song, fixing a
  `.txt`, switching the audio to another version…), help with every shortcut and a glossary **for the
  curious** explaining what ffmpeg, yt-dlp, the CPU and GPU, local AI models, etc. are.
- **Guided tour** the first time (and always in **Help**): it points at each part of the program, explains
  what it is for and lets you try some of them right there with a sample song.
- **Every AI model explained** where you choose it: what it does well, its limits and when to use it.
- Tells you when a new version is available.
- An example song (the traditional «Asturias, patria querida», public domain) to try everything
  without any file of your own.

## Download

Every change is built automatically for **Linux, Windows and macOS** (the *Actions* tab).
Published versions (tags `v…`) are on the **Releases** page:

| System | File | How to open |
|---|---|---|
| Linux (PC) | `UltraStarT-…-Linux-x86_64.AppImage` | Make it executable (`chmod +x`) and open it. |
| Linux (ARM: Raspberry Pi 4/5, ARM laptops) | `UltraStarT-…-Linux-aarch64.AppImage` | Same as above. |
| Windows (PC) | `UltraStarT-…-Windows-x64.zip` | Unzip and open `UltraStarT.exe`. [Does Windows warn you?](#windows-warns-you-when-opening-it) |
| Windows (ARM: Snapdragon, Surface) | `UltraStarT-…-Windows-arm64.zip` | Same as above. |
| macOS | `UltraStarT-…-macOS.dmg` (Apple Silicon and Intel) | Drag the app to Applications. It is not signed by Apple, so the first time right-click → *Open*. |

### Windows warns you when opening it
The first time, a blue window may appear: **«Windows protected your PC»**. It doesn't mean a virus was
found, only that Windows doesn't know the file yet: the app is free and has no paid digital signature, and
every new version starts from zero. It happens to many small free programs.

**To open it:** press *More info* and then *Run anyway*.

**To check your download first:**
1. Download it only from this project's **Releases** page.
2. Open PowerShell in the download folder and type `Get-FileHash` and the name of the `.zip`.
3. The result must match that file's **SHA-256** on the version's page (upper or lower case doesn't
   matter). GitHub works it out from the files it builds itself from the public code; if it doesn't match,
   delete the file and don't open it. (Since version 0.17.2.)

If it is an **antivirus** saying it found a specific threat, don't force it: check the SHA-256 and tell us in
*Issues*. If *Smart App Control* is on in your Windows 11, it may block the app with no way to go on.

### Extra tools
The app installs these itself from **Help → ⬇ Set up the program** or **Tools → Local AI tools and dependencies**, inside its own
folder and without administrator rights. All the AIs run on your computer; install only the ones
you want (each step only offers the installed ones):

| For | Tool | Approximate size |
|---|---|---|
| Separating the voice (step 1) | **Demucs** | about 3 GB with PyTorch |
| | **RoFormer** and the choir separator (audio-separator) | a little more; models download when used |
| Finding the pitch (step 2) | **CREPE** | a little more (uses Demucs's PyTorch) |
| | **RMVPE** | about 450 MB, no PyTorch |
| Recognising the lyrics (step 3) | **Whisper** | uses Demucs's PyTorch |
| | **WhisperX** | 2–3 GB, in its own folder |
| Dependencies | **ffmpeg** (convert audio and video) and **yt-dlp** (YouTube) | about 80 MB and 35 MB |

They download in the background, one after another: you can queue several and keep working, and also
download the AI models ahead of time. Next to each model you see roughly how much memory it needs
(VRAM on the GPU, RAM on the processor) and whether it fits in your computer: from 1 GB for
the smallest to about 10 GB for Whisper large-v3.

You don't need Python: if it can't find it, the app downloads **uv**, which brings its own Python.

**GPU:** the app detects yours (NVIDIA, AMD, Intel or Apple) and installs the PyTorch that
suits it: CUDA for NVIDIA (Linux and Windows) and ROCm for AMD (Linux). With them the AIs are much
faster. In the tools window you can choose whether the AIs use the **GPU** or the
**processor** (or leave it on automatic).

Without ffmpeg the editor and Game mode work with MP3, AAC (M4A), OGG, WAV and FLAC audio; Opus audio
and the videos (preview and Game mode) need ffmpeg.

On Linux, sound plays through PipeWire, PulseAudio or ALSA (`pw-cat`, `pacat`, `aplay`) or `ffplay`.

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
- **YouTube doesn't download:** in *Tools → Local AI tools and dependencies* go to *Dependencies* and press *Update* on yt-dlp. The same window updates ffmpeg and every AI.
- **Whisper's words land in the wrong place:** in step 3 press *Fit the words to the voice*.
- **I switched the audio to another version and the notes don't match:** in *Replace the audio* press
  *Fit the notes to the voice* and go through the *Final check*; adjust the video with *Video delay*.
- **I can't see the options at the bottom or a window doesn't fit:** the tools are separate windows
  that can be enlarged; in *Preferences* you can also lower the *interface size*.
- **Two microphones on one adapter and both players hear the same:** the input arrives in mono. Set
  it to stereo in the system (on Windows, the *Open Windows recording settings* button in the *Players* section goes
  straight to that setting).
- **I hardly get any points on Strict:** the song may be out of your range. If you sing the right note in
  another octave, the screen tells you; choose songs by singers with a voice like yours, or play on
  *Hard*, where any octave counts.
- **The metronome is very fast:** it shouldn't: it clicks at the real tempo even when the BPM is multiplied for more resolution. If it does, check the BPM.

## Command line and debugging

Some utilities work without opening the window, for scripts and tests (`UltraStarT --help` lists them all):

```
UltraStarT --check <song.txt or folder>     # problems of each song (--json for scripts)
UltraStarT --analyze song.mp3               # notes, tempo and GAP into a .txt (never overwrites without --force)
UltraStarT --info                           # version, system, ffmpeg, yt-dlp, AI tools and microphones
UltraStarT --log                            # opens the app keeping a debug log
UltraStarT --renderer glow                  # another way of drawing the window, if it looks wrong
```

Exit codes: 0 fine, 1 some song has serious problems, 2 error.
In the app, **Help → 🐞 Debug report** shows the same as `--info` with a button to copy it, turns the debug
log on and tells you if there is a report from an earlier crash (`ultimo_fallo.txt` in the data folder).
Paste it when opening an issue.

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
please say your system, the app version (menu *Help → About UltraStarT*) and, if possible, attach the `.txt`.

## License

UltraStarT is free software under the [MIT license](LICENSE).

It uses these third-party libraries, each with its own license: egui/eframe, image, rustfft, rfd,
serde_json and cpal (MIT or Apache-2.0), and Symphonia (MPL-2.0). Tools installed separately
(ffmpeg, yt-dlp, Demucs, audio-separator and the RoFormer, CREPE, RMVPE, Whisper and WhisperX models) and the LibreOffice dictionaries downloaded for the spell checker
have their own licenses and are not part of this program.

## Notices

- **Independent project.** UltraStarT is not affiliated with or endorsed by UltraStar Deluxe,
  UltraStar WorldParty, Vocaluxe, Performous or their authors. The name «UltraStar» only says which karaoke programs the
  songs it makes work with. «UltraStar» and the other names belong to their owners.
- **Original code.** All of UltraStarT's code, including Game mode and kiosk mode, is written from
  scratch; it contains no code, images, sounds or themes from those programs. It only reads and
  writes the `.txt` song format, which is public and used by many programs.
- **Song rights.** Music, lyrics, videos and covers have their own copyright. Use them only when you
  have permission, and respect the terms of the sites you download them from (for example YouTube).
- **No warranty.** Provided as is, without warranty of any kind, as the MIT license says.
