//! Song manager ▸ «📥 Importar datos desde un CSV…»: the list exported to Excel (or any sheet with
//! columns Artista, Título, Idioma, Edición, Género, Año, Autor and maybe Carpeta), corrected
//! there and read back: each song gets the data written in its row. Nothing changes until the
//! list of changes is accepted, and the batch can be undone.

use super::manager::{field_label, field_of, Change, FIELDS};
use super::*;
use crate::project::SongEntry;
use std::path::PathBuf;

/// The rows of a CSV: «;», «,» or tab between columns (whichever the first line uses most),
/// quotes as Excel writes them, with or without the UTF-8 mark.
pub(crate) fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let text = text.trim_start_matches('\u{feff}');
    let first = text.lines().next().unwrap_or("");
    let sep = [';', ',', '\t'].into_iter().max_by_key(|c| first.matches(*c).count()).unwrap_or(';');
    let mut rows = vec![];
    let mut row = vec![];
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    cell.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                cell.push(c);
            }
        } else if c == '"' && cell.is_empty() {
            quoted = true;
        } else if c == sep {
            row.push(std::mem::take(&mut cell));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut cell));
            if row.iter().any(|c| !c.trim().is_empty()) {
                rows.push(std::mem::take(&mut row));
            } else {
                row.clear();
            }
        } else {
            cell.push(c);
        }
    }
    row.push(cell);
    if row.iter().any(|c| !c.trim().is_empty()) {
        rows.push(row);
    }
    rows
}

/// The column of each of the FIELDS (and of the folder), by its name in any language of the app
/// or as the tag (ARTIST, TITLE…).
fn columns(head: &[String]) -> ([Option<usize>; 7], Option<usize>) {
    let norm = |s: &str| s.trim().trim_start_matches('#').to_lowercase();
    let find = |names: Vec<String>| head.iter().position(|h| names.contains(&norm(h)));
    let mut cols = [None; 7];
    for (i, c) in cols.iter_mut().enumerate() {
        let mut names: Vec<String> = crate::i18n::all_translations(field_key(i)).iter().map(|s| norm(s)).collect();
        names.push(norm(FIELDS[i]));
        if i == 6 {
            names.push("author".into());
        }
        *c = find(names);
    }
    let mut folder: Vec<String> = crate::i18n::all_translations("Carpeta").iter().map(|s| norm(s)).collect();
    folder.push("folder".into());
    (cols, find(folder))
}

/// The Spanish name (the translation key) of each field.
fn field_key(i: usize) -> &'static str {
    ["Artista", "Título", "Idioma", "Edición", "Género", "Año", "Autor"][i]
}

/// What would change: for each row of the CSV, its song (by its folder, or by artist and title)
/// and the data that is different. Empty cells don't erase anything. Also how many rows were
/// left out (no song or more than one, or the song open in the editor).
pub(crate) fn plan_import(songs: &[SongEntry], csv: &[Vec<String>], open: Option<&PathBuf>) -> Result<(Vec<Change>, usize), String> {
    let Some(head) = csv.first() else { return Err(t("El archivo está vacío").into()) };
    let (cols, folder_col) = columns(head);
    if cols.iter().all(std::option::Option::is_none) {
        return Err(t("No se encuentran las columnas (Artista, Título, Idioma, Edición, Género, Año, Autor): usa la lista exportada con «📤 Exportar a Excel (CSV)…»").into());
    }
    let same = |a: &str, b: &str| a.trim().to_lowercase() == b.trim().to_lowercase();
    let cell = |row: &Vec<String>, c: Option<usize>| c.and_then(|c| row.get(c)).map(|s| s.trim().to_string()).unwrap_or_default();
    let mut changes = vec![];
    let mut skipped = 0;
    let mut done: Vec<&PathBuf> = vec![];
    for row in &csv[1..] {
        let (artist, title, folder) = (cell(row, cols[0]), cell(row, cols[1]), cell(row, folder_col));
        let by_name = |e: &&SongEntry| same(&e.artist, &artist) && same(&e.title, &title);
        let mut found: Vec<&SongEntry> = if folder.is_empty() {
            songs.iter().filter(by_name).collect()
        } else {
            songs.iter().filter(|e| e.txt.parent().map(|p| p.display().to_string() == folder).unwrap_or(false)).collect()
        };
        if found.len() > 1 {
            found.retain(by_name);
        }
        let [e] = found[..] else {
            skipped += 1;
            continue;
        };
        if Some(&e.txt) == open || done.contains(&&e.txt) {
            skipped += 1;
            continue;
        }
        done.push(&e.txt);
        let mut tags = vec![];
        let mut what = vec![];
        for (i, c) in cols.iter().enumerate() {
            let v = cell(row, *c);
            if c.is_some() && !v.is_empty() && v != field_of(e, i).trim() {
                tags.push((FIELDS[i].to_string(), v.clone()));
                what.push(format!("{}: «{}» → «{}»", field_label(i), field_of(e, i).trim(), v));
            }
        }
        if !tags.is_empty() {
            changes.push(Change { txt: e.txt.clone(), what: format!("{} — {}: {}", e.artist, e.title, what.join(", ")), tags, ..Default::default() });
        }
    }
    Ok((changes, skipped))
}

impl App {
    pub(super) fn import_csv(&mut self) {
        let Some(path) = rfd::FileDialog::new().set_title(t("Importar datos desde un CSV")).add_filter("CSV", &["csv", "txt"]).pick_file() else { return };
        let text = match crate::textenc::read(&path) {
            Ok((text, _)) => text,
            Err(e) => {
                self.status = tf("No se pudo leer: {}", &[e.to_string()]);
                return;
            }
        };
        let songs: Vec<SongEntry> = self.manager.rows.iter().map(|r| r.e.clone()).collect();
        match plan_import(&songs, &parse_csv(&text), self.txt_path.as_ref()) {
            Ok((changes, skipped)) => self.manager.pending = Some((t("📥 Importar datos desde un CSV").to_string(), changes, skipped)),
            Err(e) => self.status = e,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_sheet_and_plans_its_data() {
        let csv = "\u{feff}Artista;Título;Idioma;Año;Carpeta\r\nAlba;\"Desde; la orilla\";Spanish;2001;/m/a\r\nBruma;Niebla;English;;\r\nNadie;Nada;French;1999;\r\n";
        let rows = parse_csv(csv);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[1][1], "Desde; la orilla");
        let songs = vec![
            SongEntry { txt: "/m/a/x.txt".into(), artist: "Alba".into(), title: "Desde; la orilla".into(), language: "Spanish".into(), ..Default::default() },
            SongEntry { txt: "/m/b/y.txt".into(), artist: "bruma".into(), title: "NIEBLA".into(), year: "1990".into(), ..Default::default() },
        ];
        let (changes, skipped) = plan_import(&songs, &rows, None).unwrap();
        // Alba: the year; Bruma: its capitals and the language (its empty year stays); Nadie: no such song
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[0].tags, vec![("YEAR".to_string(), "2001".to_string())]);
        let tag = |k: &str, v: &str| (k.to_string(), v.to_string());
        assert_eq!(changes[1].tags, vec![tag("ARTIST", "Bruma"), tag("TITLE", "Niebla"), tag("LANGUAGE", "English")]);
        assert_eq!(skipped, 1);
        // English headers and commas work too
        let rows = parse_csv("Artist,Title,Genre\nAlba,Desde; la orilla,Pop\n");
        let (changes, _) = plan_import(&songs, &rows, None).unwrap();
        assert_eq!(changes[0].tags, vec![("GENRE".to_string(), "Pop".to_string())]);
        assert!(plan_import(&songs, &parse_csv("a;b\n1;2\n"), None).is_err());
    }
}
