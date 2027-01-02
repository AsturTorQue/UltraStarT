//! Checks on the whole program without its window: changing from one song to another, work that
//! isn't saved, and the keys.

use super::safety::Leave;
use super::*;
use crate::project::SongEntry;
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

#[test]
fn a_longer_choice_doesnt_move_what_is_beside_it() {
    let all = ["Sí", "Una opción bastante más larga que las demás"];
    let places: Vec<(f32, f32)> = all
        .iter()
        .map(|chosen| {
            let ctx = egui::Context::default();
            let mut at = (0.0, 0.0);
            for _ in 0..3 {
                let _ = ctx.run(Default::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            kit::choice(ui, "lista", 60.0, *chosen, all, |_| {});
                            at.0 = ui.label("x").rect.left();
                            let size = kit::fit(ui, all);
                            ui.add(egui::Button::new(*chosen).min_size(size));
                            at.1 = ui.label("x").rect.left();
                        });
                    });
                });
            }
            at
        })
        .collect();
    assert!((places[0].0 - places[1].0).abs() < 1.0 && (places[0].1 - places[1].1).abs() < 1.0, "{places:?}");
}

#[test]
fn the_microphones_open_from_the_tools_menu() {
    let (_g, mut a) = start();
    a.screen = Screen::Home;
    a.open_mics();
    assert!(a.show_singers && a.singers_all);
    // in the game, its own page
    a.show_singers = false;
    a.screen = Screen::Game;
    a.open_mics();
    assert!(!a.show_singers && a.game.tab == game::GameTab::People);
}

#[test]
fn songs_at_random_follow_the_criteria() {
    let (_g, mut a) = start();
    let list: Vec<SongEntry> = (0..40)
        .map(|i| SongEntry {
            txt: PathBuf::from(format!("{i}.txt")),
            artist: "Prueba".into(),
            title: i.to_string(),
            language: if i % 8 == 0 { "Español" } else { "English" }.into(),
            year: (1970 + i).to_string(),
            ..Default::default()
        })
        .collect();
    a.game.random.langs = vec!["es".into()];
    assert_eq!(a.random_pool(&list), [0, 8, 16, 24, 32]);
    // three different ones each time, until there are no more
    for n in [3, 5, 5] {
        a.game_random3(&list);
        let mut got: Vec<_> = a.game.playlist.iter().map(|e| e.txt.clone()).collect();
        got.sort();
        got.dedup();
        assert_eq!(got.len(), n);
        assert!(a.game.playlist.iter().all(|e| e.language == "Español"));
    }
    (a.game.random.from, a.game.random.to) = (Some(1980), Some(1989));
    assert_eq!(a.random_pool(&list), [16]);
    a.game.random.duets = true;
    assert!(a.random_pool(&list).is_empty());
    // they are remembered
    a.save_config();
    assert_eq!(randomrules::RandomRules::from_config(&a.config, "azar"), a.game.random);
    // the grid's are others, and the filters saved by older versions still count
    assert!(!randomrules::RandomRules::from_config(&a.config, "kiosko").on());
    a.config.set("kiosko_duetos", "1");
    let old = kiosk::KioskView::from_config(&a.config).only;
    assert!(old.duets && !old.video);
    a.game.kv.only.langs = vec!["en".into()];
    assert_eq!(a.songs_like(&a.game.kv.only, &list).len(), 35);
}

#[test]
fn the_library_is_checked_in_the_folder_of_the_game() {
    let (_g, mut a) = start();
    a.ultrastar_dir = None;
    assert_eq!(a.libcheck_root(), a.library);
    a.game.source = Some(PathBuf::from("mis canciones"));
    assert_eq!(a.libcheck_root(), PathBuf::from("mis canciones"));
    a.libcheck.root = Some(PathBuf::from("otra"));
    assert_eq!(a.libcheck_root(), PathBuf::from("otra"));
}

#[test]
fn only_the_lyrics_nobody_touched_get_the_new_size() {
    let (_g, _) = start();
    let file = crate::config::config_dir().join("ajustes.txt");
    for (saved, want) in [("letra=2.00", 1.25), ("letra=1.80", 1.8)] {
        files::write_whole(&file, format!("idioma=es\nformatos_v2=1\navisar_versiones=0\naspecto_canto={saved}\n")).unwrap();
        let a = App::new(&eframe::CreationContext::_new_kittest(egui::Context::default()), None, None);
        assert_eq!(a.look.lyrics, want);
    }
    // and only once
    files::write_whole(&file, "idioma=es\nformatos_v2=1\navisar_versiones=0\nletra_v2=1\naspecto_canto=letra=2.00\n").unwrap();
    assert_eq!(App::new(&eframe::CreationContext::_new_kittest(egui::Context::default()), None, None).look.lyrics, 2.0);
}

#[test]
fn the_kiosk_leaves_room_for_the_songs_on_any_screen() {
    let (_g, mut a) = start();
    a.screen = Screen::Game;
    a.game.kiosk = true;
    // the sizes in points of: a 4K TV at 300 % and 250 %, Full HD, a laptop and a 4K without scaling
    for (w, h) in [(1280.0, 720.0), (1536.0, 864.0), (1920.0, 1080.0), (1366.0, 768.0), (3840.0, 2160.0), (1024.0, 768.0)] {
        for scale in [1.0, 1.6] {
            a.game.kv.scale = scale;
            let ctx = egui::Context::default();
            let mut left = egui::Rect::NOTHING;
            for _ in 0..6 {
                let z = ctx.zoom_factor();
                let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h) / z)), ..Default::default() };
                let _ = ctx.run(input, |ctx| {
                    a.ui_zoom_tick(ctx);
                    a.kiosk_screen(ctx);
                    left = ctx.available_rect();
                });
            }
            let all = ctx.screen_rect();
            let last = a.game.kv.bar_place(&ctx);
            assert!(left.height() > all.height() * if scale > 1.0 { 0.55 } else { 0.8 }, "{w} × {h}, {scale}: {left:?} de {all:?}");
            assert!(last.is_some_and(|r| all.contains_rect(r)), "{w} × {h}, {scale}: «Salir» en {last:?} de {all:?}");
        }
    }
}

#[test]
fn the_log_has_the_signs_of_the_progress_bars() {
    let (_g, _a) = start();
    let ctx = egui::Context::default();
    App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), None, None);
    let _ = ctx.run(Default::default(), |_| {});
    for c in "áéíóúñç█▏▎▍▌▋▊▉━╸╺─│✔".chars() {
        assert!(ctx.fonts(|f| f.has_glyph(&egui::FontId::monospace(13.0), c)), "{c}");
    }
    // and those of all the texts, in every language, and of the manual
    let texts = crate::i18n_table::TABLE.iter().flat_map(|r| r.iter().copied()).chain((0..6).map(crate::manual::text));
    let missing: BTreeSet<char> = texts.flat_map(str::chars).filter(|c| !c.is_control() && *c != '\u{fe0f}' && !ctx.fonts(|f| f.has_glyph(&egui::FontId::proportional(15.0), *c))).collect();
    assert!(missing.is_empty(), "{missing:?}");
    for c in manualwin::CHAPTERS.iter().flat_map(|c| c.0.chars()).chain(guide::TOUR.iter().flat_map(|s| s.icon.chars())).chain("💡👉⚠✔›→←↑↓◀▶−▾".chars()) {
        assert!(ctx.fonts(|f| f.has_glyph(&egui::FontId::proportional(15.0), c)), "{c}");
    }
}

#[test]
fn neon_is_the_first_theme_and_a_chosen_one_stays() {
    let (_g, a) = start();
    assert!(a.theme_id == ThemeId::Neon);
    let file = crate::config::config_dir().join("ajustes.txt");
    files::write_whole(&file, "idioma=es\nformatos_v2=1\navisar_versiones=0\ntema=dark\n").unwrap();
    assert!(App::new(&eframe::CreationContext::_new_kittest(egui::Context::default()), None, None).theme_id == ThemeId::Dark);
}

#[test]
fn the_panel_on_the_right_keeps_its_width_with_everything_open() {
    let (_g, mut a) = start();
    a.open_txt_path(song_file("Panel derecho", TWO));
    a.audio = Some(sound());
    (a.vocal, a.backing) = (Some(sound()), Some(sound()));
    a.screen = Screen::Editor;
    a.song.duet = true;
    (a.show_mixer, a.phrase_review.on) = (true, true);
    for simple in [false, true] {
        a.simple = simple;
        for chosen in [vec![], vec![0], vec![0, 1]] {
            a.selected = chosen.iter().copied().collect();
            let ctx = egui::Context::default();
            let mut edge = 0.0;
            for _ in 0..5 {
                let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0))), ..Default::default() };
                let _ = ctx.run(input, |ctx| {
                    a.right_panel(ctx);
                    edge = 1280.0 - ctx.available_rect().right();
                });
            }
            assert!((edge - notepanel::RIGHT_W - foldpanels::STRIP_W).abs() < 20.0, "{chosen:?}, simple {simple}: {edge}");
        }
    }
    // looking at it changes nothing
    assert!(!a.unsaved());
}

#[test]
fn the_panel_on_the_left_keeps_its_width_in_every_step() {
    let (_g, mut a) = start();
    a.open_txt_path(song_file("Panel", TWO));
    a.audio = Some(sound());
    a.screen = Screen::Editor;
    a.song.duet = true;
    (a.song.start, a.song.end, a.song.preview_start) = (100.0, 200_000.0, 50.0);
    (a.song.medley_start, a.song.medley_end) = (Some(1000), Some(2000));
    for simple in [false, true] {
        a.simple = simple;
        for step in 0..home::STEPS.len() {
            a.step = step;
            let ctx = egui::Context::default();
            let mut edge = 0.0;
            for _ in 0..5 {
                let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0))), ..Default::default() };
                let _ = ctx.run(input, |ctx| {
                    a.left_panel(ctx);
                    edge = ctx.available_rect().left();
                });
            }
            // (something that didn't fit pushed the map to the right)
            assert!((edge - ui::LEFT_W - foldpanels::STRIP_W).abs() < 20.0, "step {}, simple {simple}: {edge}", step + 1);
        }
    }
}

#[test]
fn the_side_panels_fold_and_stay_folded() {
    let (_g, mut a) = start();
    a.open_txt_path(song_file("Plegar", TWO));
    a.screen = Screen::Editor;
    a.tour = None;
    let ctx = egui::Context::default();
    let room = |a: &mut App| {
        let mut r = egui::Rect::NOTHING;
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0))), ..Default::default() };
            let _ = ctx.run(input, |ctx| {
                a.left_panel(ctx);
                a.right_panel(ctx);
                r = ctx.available_rect();
            });
        }
        r
    };
    let open = room(&mut a);
    a.fold_panel(foldpanels::Side::Left, true);
    let one = room(&mut a);
    assert!(one.left() < 40.0 && (one.right() - open.right()).abs() < 1.0, "{one:?}");
    a.fold_panel(foldpanels::Side::Right, true);
    let both = room(&mut a);
    assert!(both.width() > 1280.0 - 2.0 * foldpanels::FOLDED_W - 10.0, "{both:?}");
    // the next time it opens as it was left
    let b = App::new(&eframe::CreationContext::_new_kittest(egui::Context::default()), None, None);
    assert!(b.left_folded && b.right_folded);
    // the guided tour shows them, without changing what was chosen
    a.tour = Some(0);
    assert!(!a.panel_folded(foldpanels::Side::Left) && a.left_folded);
    a.tour = None;
    a.fold_panel(foldpanels::Side::Left, false);
    a.fold_panel(foldpanels::Side::Right, false);
    assert!((room(&mut a).width() - open.width()).abs() < 1.0);
    assert!(!a.unsaved());
}

/// One frame of the start screen or the editor, with the guided tour over it.
fn tour_frame(a: &mut App, ctx: &egui::Context, size: Vec2, press: Option<Key>) {
    let events = press.map(|key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }).into_iter().collect();
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, size)), events, ..Default::default() };
    let _ = ctx.run(input, |ctx| {
        a.anchors.clear();
        a.handle_keys(ctx);
        a.top_bar(ctx);
        if a.screen == Screen::Home {
            a.home(ctx);
        } else {
            a.steps_bar(ctx);
            a.bottom_bar(ctx);
            a.left_panel(ctx);
            a.right_panel(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                let r = ui.available_rect_before_wrap();
                a.anchor("editor", r);
                a.editor_panes(ui);
            });
        }
        a.tour_overlay(ctx);
    });
}

#[test]
fn the_guided_tour_goes_through_every_part() {
    for size in [Vec2::new(1280.0, 720.0), Vec2::new(900.0, 600.0)] {
        let (_g, mut a) = start();
        a.show_setup = false;
        a.step = 2;
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(Pos2::ZERO, size);
        a.start_tour();
        for i in 0..guide::TOUR.len() {
            assert_eq!(a.tour, Some(i));
            for _ in 0..40 {
                tour_frame(&mut a, &ctx, size, None);
            }
            // what it talks about is in sight, and the whole card too
            let key = guide::TOUR[i].key;
            if !key.is_empty() {
                let r = a.anchors.get(key).unwrap_or_else(|| panic!("{key}"));
                assert!(r.intersect(screen).height() >= r.height().min(30.0), "{key}: {r:?}");
            }
            let card = ctx.memory(|m| m.area_rect(egui::Id::new("tour_card").with(i))).unwrap();
            assert!(screen.contains_rect(card), "{key}: {card:?}");
            if i + 1 < guide::TOUR.len() {
                tour_frame(&mut a, &ctx, size, Some(Key::ArrowRight));
            }
        }
        // the sample song was for the tour: it goes away with it
        assert!(a.guide.demo);
        tour_frame(&mut a, &ctx, size, Some(Key::Enter));
        assert!(a.tour.is_none() && a.screen == Screen::Home && a.audio.is_none() && !a.unsaved() && a.safety.recovery.is_none());
    }
}

#[test]
fn the_guided_tour_leaves_an_open_song_alone() {
    let (_g, mut a) = start();
    a.show_setup = false;
    a.open_txt_path(song_file("Mia", TWO));
    a.screen = Screen::Editor;
    a.step = 2;
    let ctx = egui::Context::default();
    let size = Vec2::new(1280.0, 720.0);
    let before = a.song.clone();
    a.start_tour();
    let first = a.tour.unwrap();
    assert!(first > 0 && !a.guide.demo);
    // keys that change notes do nothing meanwhile, in any part
    for i in first..guide::TOUR.len() {
        for k in [Key::Delete, Key::ArrowUp, Key::H, Key::T] {
            tour_frame(&mut a, &ctx, size, Some(k));
        }
        assert_eq!(a.tour, Some(i));
        if i + 1 < guide::TOUR.len() {
            tour_frame(&mut a, &ctx, size, Some(Key::ArrowRight));
        }
    }
    tour_frame(&mut a, &ctx, size, Some(Key::ArrowLeft));
    tour_frame(&mut a, &ctx, size, Some(Key::ArrowLeft));
    assert_eq!(a.step, 4);
    tour_frame(&mut a, &ctx, size, Some(Key::Escape));
    assert!(a.tour.is_none() && a.screen == Screen::Editor && a.step == 2);
    assert!(a.song == before && a.txt_path.is_some() && !a.unsaved());
}
