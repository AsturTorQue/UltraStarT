//! A check over a real song collection (only read, never written): every song goes through the
//! readers, the checks and the text tools, to find the ones that make something fail. It runs
//! only when UST_REAL_SONGS points to a songs folder:
//! `UST_REAL_SONGS=/path/to/songs cargo test real_collection -- --nocapture`

use super::*;
use crate::song::{self, FormatVersion};

fn txts(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            txts(&p, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("txt")) {
            out.push(p);
        }
    }
}

fn one(p: &std::path::Path) -> Result<(), String> {
    let bytes = std::fs::read(p).map_err(|e| e.to_string())?;
    let (text, _) = crate::textenc::decode(&bytes);
    one_text(&text, p)
}

fn one_text(text: &str, p: &std::path::Path) -> Result<(), String> {
    let s = match Song::from_txt(text) {
        Ok(s) => s,
        Err(e) if p.is_file() => return Err(format!("no se lee: {e}")),
        Err(_) => return Ok(()),
    };
    // reading what was written gives the same notes
    for v in [FormatVersion::Classic, FormatVersion::V110] {
        let again = Song::from_txt(&s.to_txt(v)).map_err(|e| format!("roundtrip: {e}"))?;
        if again.notes.len() != s.notes.len() {
            return Err(format!("roundtrip: {} notes → {}", s.notes.len(), again.notes.len()));
        }
    }
    let _ = crate::check::check(&s);
    let _ = crate::check::difficulty(&s);
    let mut f = s.clone();
    crate::check::fix(&mut f, &[crate::check::Kind::Overlap, crate::check::Kind::Empty, crate::check::Kind::LongPhrase]);
    let _ = crate::check::breaks_at_pauses(&mut f.clone(), 1.0);
    let _ = crate::check::auto_golden(&mut f, 0.1);
    let _ = batch::find_chorus(&s);
    let _ = game::short_window(&s, 60.0);
    for player in 0..2u8 {
        let lyr = song::lyrics_from_notes(&s, player);
        let syl = song::syllables_from_hyphenated(&lyr);
        let spans = lyricsbox::lyric_spans(&lyr);
        if spans.len() != syl.len() {
            return Err(format!("spans {} vs lines {}", spans.len(), syl.len()));
        }
        let b = song::stanza_breaks(&lyr);
        let _ = song::with_stanza_breaks(&lyr, &b);
        let _ = song::glued_after_hold(&s, player);
        let _ = lyricscheck::words_on_notes(&s, player);
        let texts: Vec<(&str, bool)> = s.notes.iter().filter(|n| n.player == player).map(|n| (n.text.as_str(), n.line_break_after)).collect();
        for w in ["a", "e", "ñ", "á", " ", "~", "la ", "ó n"] {
            for case in [false, true] {
                let found = notetools::find_in_syllables(&texts, w, case);
                let mut tx: Vec<String> = texts.iter().map(|x| x.0.to_string()).collect();
                for p in found.iter().rev() {
                    notetools::replace_pieces(&mut tx, p, "X");
                }
            }
        }
        let _ = song::hyphenate_text(&lyr, song::SyllableLang::Spanish);
    }
    let clip = notetools::notes_to_text(&s.notes);
    let back = notetools::notes_from_text(&clip);
    if back.len() != s.notes.len() {
        return Err(format!("clipboard {} → {}", s.notes.len(), back.len()));
    }
    let _ = crate::project::read_entry(p);
    let _ = batch::run_tasks(text, false, p.parent().unwrap_or(p), &[]);
    Ok(())
}

#[test]
fn real_collection() {
    let Ok(dir) = std::env::var("UST_REAL_SONGS") else { return };
    let mut all = vec![];
    txts(std::path::Path::new(&dir), &mut all);
    let mut bad = vec![];
    std::panic::set_hook(Box::new(|i| {
        if let Some(l) = i.location() {
            println!("  at {}:{}", l.file(), l.line());
        }
    }));
    for p in &all {
        match std::panic::catch_unwind(|| one(p)) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => bad.push(format!("{}: {e}", p.display())),
            Err(e) => {
                let m = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                bad.push(format!("{}: PANIC {m}", p.display()));
            }
        }
    }
    let _ = std::panic::take_hook();
    println!("{} songs, {} with problems", all.len(), bad.len());
    for b in &bad {
        println!("{b}");
    }
}

/// Songs written badly on purpose: nothing may make the program fail.
#[test]
fn odd_songs_dont_break_anything() {
    let head = |bpm: &str, gap: &str| format!("#TITLE:T\n#ARTIST:A\n#BPM:{bpm}\n#GAP:{gap}\n");
    let bodies = [
        ": 0 4 5 Ho\n: 4 4 5 la \n- 10\n: 12 0 5 x\n: 12 -3 5 y\nE\n",
        ": 0 4 5  \n: 4 4 5 ~\n- 8\n- 9\n: 10 2 5 ~\nE\n",
        "P1\n: 0 4 5 Ho\n- 6\nP2\n: 0 4 7 la\nP3\n: 2 2 2 ñá \nE\n",
        "\u{feff}: 0 4 5 Ñ\r\n* 4 4 99999 ó\r\nF 8 2 -999 ü\r\nR 10 2 0 ç\r\nG 12 2 0 €\r\n- 5000\r\nE\r\n",
        ": 2147483000 4 5 big\n: -2147483000 4 5 small\nE\n",
        "",
        "- 0\nE\n",
        ": 0 4 5\n:\n: a b c\n: 1 2\nE\n",
    ];
    let tmp = std::env::temp_dir();
    for (bpm, gap) in [("300", "0"), ("0", "0"), ("-5", "-100"), ("0,5", "99999999"), ("abc", "x"), ("1e9", "1")] {
        for b in bodies {
            let text = format!("{}{}", head(bpm, gap), b);
            let r = std::panic::catch_unwind(|| one_text(&text, &tmp));
            assert!(r.is_ok(), "falla con BPM {bpm} GAP {gap}:\n{b}");
        }
    }
}
