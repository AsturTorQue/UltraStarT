//! User manual, one text per interface language (same order as `i18n::LANGS`).
//! Format: "# " chapter, "## " section, "- " bullet, other lines are paragraphs.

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
    #[test]
    fn every_language_has_the_main_chapters() {
        let es = super::text(0).lines().filter(|l| l.starts_with("# ")).count();
        for (i, t) in super::TEXTS.iter().enumerate() {
            let n = t.lines().filter(|l| l.starts_with("# ")).count();
            assert!(n >= 10 && n + 1 >= es, "language {i} has {n} chapters");
        }
    }
}
