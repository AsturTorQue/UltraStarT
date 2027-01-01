//! Checks on the whole program without its window: changing from one song to another, work that
//! isn't saved, and the keys.

use super::safety::Leave;
use super::*;
use std::sync::{Mutex, MutexGuard};

/// These tests share the folder of settings and data (one of their own, see config.rs): one at
/// a time, each starting with it empty.
fn start() -> (MutexGuard<'static, ()>, App) {
    static ONE: Mutex<()> = Mutex::new(());
    let g = files::lock(&ONE);
    let _ = std::fs::remove_file(crate::config::data_dir().join("recuperacion.txt"));
    let _ = std::fs::remove_file(crate::config::data_dir().join("recuperacion_anterior.txt"));
    (g, app())
}

fn app() -> App {
    files::write_whole(&crate::config::config_dir().join("ajustes.txt"), "idioma=es\nformatos_v2=1\navisar_versiones=0\n").unwrap();
    App::new(&eframe::CreationContext::_new_kittest(egui::Context::default()), None, None)
}

fn song_file(name: &str, notes: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ust-app-{}", std::process::id())).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.txt"));
    std::fs::write(&p, format!("#TITLE:{name}\n#ARTIST:Prueba\n#MP3:nada.mp3\n#BPM:300\n#GAP:1000\n{notes}E\n")).unwrap();
    p
}

const TWO: &str = ": 0 4 0 ho\n: 4 4 2 la\n";

fn sound() -> Arc<AudioData> {
    Arc::new(AudioData::from_channels(22050, vec![vec![0.0; 2205]], None))
}

fn key(app: &mut App, key: Key) {
    let ctx = egui::Context::default();
    let input = egui::RawInput { events: vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }], ..Default::default() };
    let _ = ctx.run(input, |ctx| app.handle_keys(ctx));
}

#[test]
fn nothing_of_a_song_stays_in_the_next_one() {
    let (_g, mut a) = start();
    a.open_txt_path(song_file("Uno", TWO));
    let s = sound();
    (a.audio, a.vocal, a.voice_full, a.backing, a.instrumental) = (Some(s.clone()), Some(s.clone()), Some(s.clone()), Some(s.clone()), Some(s));
    a.safety.loop_range = Some((1.0, 2.0));
    a.listen_span = Some((0, 8, 0));
    a.audio_waiting = Some(PathBuf::from("uno.mp3"));
    a.whisper_words = vec![Word { text: "hola".into(), start: 0.0, end: 1.0, line_end: false }];
    a.lrc.searched = true;
    let second = song_file("Dos", ": 0 4 5 a\n");
    a.open_txt_path(second.clone());
    assert_eq!((a.song.title.as_str(), a.song.notes.len()), ("Dos", 1));
    assert!(a.audio.is_none() && a.vocal.is_none() && a.voice_full.is_none() && a.backing.is_none() && a.instrumental.is_none());
    assert!(a.safety.loop_range.is_none() && a.listen_span.is_none() && a.audio_waiting.is_none() && a.whisper_words.is_empty() && !a.lrc.searched);
    assert_eq!(a.txt_path, Some(second.clone()));
    assert!(!a.unsaved());
    // the sample song doesn't keep the folder of the one before (its tracks were written there)
    a.load_demo();
    assert!(a.project_dir.is_none() && a.txt_path.is_none() && a.cover_src.is_none());
}

#[test]
fn the_result_of_another_song_is_dropped() {
    let (_g, mut a) = start();
    a.open_txt_path(song_file("Uno", TWO));
    let (tx, rx) = channel();
    a.job = Some(Job { rx, progress: Progress::new(), label: "prueba", started: Instant::now(), song: Some(a.song_id) });
    // refused while the task runs…
    a.leave_song(Leave::Open(song_file("Dos", ": 0 4 5 a\n")));
    assert_eq!(a.song.title, "Uno");
    // …and if the song changes anyway (the game does), the result isn't for the new one
    a.open_txt_path(song_file("Dos", ": 0 4 5 a\n"));
    assert!(a.job.is_none());
    let _ = tx.send(JobMsg::Whisper(Ok((vec!["otra letra".into()], vec![]))));
    a.poll_job();
    assert!(!a.lyrics.contains("otra"), "{}", a.lyrics);
    // a task of its own that breaks halfway leaves nothing waiting
    let (tx, rx) = channel::<JobMsg>();
    drop(tx);
    a.job = Some(Job { rx, progress: Progress::new(), label: "prueba", started: Instant::now(), song: Some(a.song_id) });
    (a.skip_analyze_once, a.pending_auto) = (true, true);
    a.poll_job();
    assert!(a.job.is_none() && !a.skip_analyze_once && !a.pending_auto);
}

#[test]
fn unsaved_changes_are_asked_about() {
    let (_g, mut a) = start();
    a.open_txt_path(song_file("Uno", TWO));
    let second = song_file("Dos", ": 0 4 5 a\n");
    a.push_undo();
    a.song.notes[0].pitch = 7;
    a.leave_song(Leave::Open(second.clone()));
    assert_eq!(a.song.title, "Uno");
    assert_eq!(a.safety.ask_leave, Some(Leave::Open(second.clone())));
    // replaced without asking: it is kept and offered
    a.safety.ask_leave = None;
    a.open_txt_path(second);
    assert!(a.safety.recovery.is_some());
    a.leave_song(Leave::Recover);
    assert_eq!((a.song.title.as_str(), a.song.notes[0].pitch), ("Uno", 7));
    assert!(a.unsaved() && a.safety.recovery.is_none());
}

#[test]
fn the_copy_of_the_last_run_is_not_written_over() {
    let (_g, mut a) = start();
    a.open_txt_path(song_file("Uno", TWO));
    a.push_undo();
    a.song.notes[0].pitch = 9;
    a.autosave_tick();
    drop(a);
    // the program starts again after a crash and another song is changed and saved
    let mut b = app();
    assert!(b.safety.recovery.is_some());
    b.open_txt_path(song_file("Dos", ": 0 4 5 a\n"));
    b.push_undo();
    b.song.notes[0].pitch = 1;
    b.autosave_tick();
    b.clear_recovery();
    b.dirty = false;
    b.leave_song(Leave::Recover);
    assert_eq!((b.song.title.as_str(), b.song.notes[0].pitch), ("Uno", 9));
}

#[test]
fn the_keys_only_change_the_song_in_the_editor() {
    let (_g, mut a) = start();
    a.open_txt_path(song_file("Uno", TWO));
    let before = a.song.clone();
    a.selected = [0].into_iter().collect();
    for screen in [Screen::Home, Screen::Game] {
        a.screen = screen;
        for k in [Key::Delete, Key::ArrowUp, Key::ArrowRight, Key::Tab, Key::G, Key::L, Key::S, Key::M, Key::Backspace] {
            key(&mut a, k);
        }
        assert!(a.song == before && a.selected.contains(&0) && !a.dirty);
    }
    a.screen = Screen::Editor;
    key(&mut a, Key::ArrowUp);
    assert_eq!(a.song.notes[0].pitch, 1);
    key(&mut a, Key::Delete);
    assert_eq!(a.song.notes.len(), 1);
}

#[test]
fn the_keys_leave_the_notes_being_dragged() {
    let (_g, mut a) = start();
    a.open_txt_path(song_file("Uno", TWO));
    a.screen = Screen::Editor;
    a.selected = [0, 1].into_iter().collect();
    let orig = a.song.notes.iter().cloned().enumerate().collect();
    a.drag = Some(Drag { mode: DragMode::Move, origin: Pos2::ZERO, origin_beat: 0.0, origin_midi: 0.0, orig, limits: vec![] });
    let ctx = egui::Context::default();
    let held = egui::Event::PointerButton { pos: Pos2::ZERO, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() };
    let delete = egui::Event::Key { key: Key::Delete, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    let _ = ctx.run(egui::RawInput { events: vec![held, delete], ..Default::default() }, |ctx| a.handle_keys(ctx));
    assert_eq!(a.song.notes.len(), 2);
    // the button let go: the key works again
    key(&mut a, Key::Delete);
    assert!(a.song.notes.is_empty());
}

#[test]
fn joining_and_moving_notes_keeps_the_rest_right() {
    let (_g, mut a) = start();
    a.open_txt_path(song_file("Dueto", "P1\n: 0 4 0 ho\n: 4 4 0 la\nP2\n: 2 30 0 tu\n"));
    // the notes of the other singer in the selection are left alone
    a.selected = (0..3).collect();
    a.merge_selected();
    assert_eq!(a.song.notes.len(), 2);
    let first = a.song.notes.iter().find(|n| n.player == 0).unwrap();
    assert_eq!((first.len, first.text.as_str()), (8, "hola"));
    // the medley goes with its notes
    (a.song.medley_start, a.song.medley_end) = (Some(10), Some(20));
    for n in &mut a.song.notes {
        n.start += 10;
    }
    a.normalize_start();
    assert_eq!((a.song.medley_start, a.song.medley_end, a.song.gap), (Some(0), Some(10), 1500.0));
    a.ripple_from(0, 6);
    assert_eq!((a.song.medley_start, a.song.medley_end), (Some(6), Some(16)));
}

#[test]
fn a_party_by_turns_keeps_every_player() {
    let (_g, mut a) = start();
    a.singers = (0..4).map(|k| singers::Singer::new(k, "")).collect();
    let all = singers::singers_to_config(&a.singers);
    a.game.party.roster = Some(all.clone());
    a.game.party.active = true;
    a.party_set_turn(0);
    assert_eq!(a.singers.len(), 2);
    a.save_config();
    assert_eq!(a.config.get("jugadores"), Some(all.as_str()));
}
