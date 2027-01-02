//! User manual, one text per interface language (same order as `i18n::LANGS`).
//! Format: "# " chapter, "## " section, "- " bullet, "> " line of a file,
//! "💡 " tip, "⚠ " warning, "✔ " what should be seen; other lines are paragraphs. Every language has the same
//! lines in the same order.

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

    /// The same chapters, sections, steps and tips, in the same order, in every language.
    #[test]
    fn every_language_says_the_same() {
        let shape = |t: &str| -> Vec<String> {
            let kind = |l: &str| ["# ", "## ", "> ", "💡 ", "⚠ ", "✔ "].iter().find(|m| l.starts_with(**m)).map(|m| m.to_string()).unwrap_or_else(|| {
                let step = l.strip_prefix("- ").and_then(|b| b.split_once(". ")).map(|x| x.0).filter(|n| n.chars().all(|c| c.is_ascii_digit()));
                step.map(|n| format!("- {n}")).unwrap_or_else(|| if l.starts_with("- ") { "- ".into() } else { "text".into() })
            });
            t.lines().filter(|l| !l.trim().is_empty()).map(kind).collect()
        };
        let es = shape(super::text(0));
        assert!(es.iter().filter(|k| *k == "# ").count() >= 19);
        for (i, t) in super::TEXTS.iter().enumerate() {
            let other = shape(t);
            let at = es.iter().zip(&other).position(|(a, b)| a != b);
            assert!(es == other, "language {i}: line {at:?} ({} and {})", es.len(), other.len());
            assert!(!t.contains("[[") && !t.contains("@@"), "language {i}");
        }
    }
}
