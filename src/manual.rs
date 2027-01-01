//! User manual, one text per interface language (same order as `i18n::LANGS`).
//! Format: "# " chapter, "## " section, "- " bullet, "> " line of a file, other lines are paragraphs.

const TEXTS: [&str; 6] = [
    include_str!("manual/es.txt"),
    include_str!("manual/en.txt"),
    include_str!("manual/pt.txt"),
    include_str!("manual/fr.txt"),
    include_str!("manual/de.txt"),
    include_str!("manual/it.txt"),
];

pub fn text(lang: usize) -> &'static str {
    TEXTS.get(lang).copied().unwrap_or(TEXTS[0])
}

#[cfg(test)]
mod tests {
    /// The song of the example is a real one: it can be read, and its times are those the text says.
    #[test]
    fn the_example_file_is_right_in_every_language() {
        for (i, t) in super::TEXTS.iter().enumerate() {
            let txt: String = t.lines().filter_map(|l| l.strip_prefix("> ")).map(|l| format!("{l}\n")).collect();
            let s = crate::song::Song::from_txt(&txt).unwrap_or_else(|e| panic!("language {i}: {e}"));
            assert_eq!((s.notes.len(), s.lines(0).len()), (8, 2), "language {i}");
            assert!((s.beat_secs() - 0.0625).abs() < 1e-9 && (s.beat_to_sec(10.0) - 2.625).abs() < 1e-9);
            assert_eq!((s.notes[2].start, s.notes[2].len, s.notes[2].pitch, s.notes[2].text.as_str()), (10, 3, 4, " el"));
            assert!(s.notes[3].kind == crate::song::NoteKind::Golden);
        }
    }

    #[test]
    fn every_language_has_the_main_chapters() {
        let es = super::text(0).lines().filter(|l| l.starts_with("# ")).count();
        for (i, t) in super::TEXTS.iter().enumerate() {
            let n = t.lines().filter(|l| l.starts_with("# ")).count();
            assert!(n >= 10 && n + 1 >= es, "language {i} has {n} chapters");
        }
    }
}
