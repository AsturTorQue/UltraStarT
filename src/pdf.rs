//! A songbook in PDF: the list of songs of the library, sorted by artist, on A4 pages
//! with a header and page numbers. Written by hand (PDF 1.4 with the built-in Helvetica
//! fonts), so no extra libraries are needed.

use crate::textenc::cp1252_byte;

pub struct Row {
    pub artist: String,
    pub title: String,
    pub extra: String,
}

const W: f32 = 595.0; // A4 in points
const H: f32 = 842.0;
const MARGIN: f32 = 50.0;
const LINE: f32 = 15.0;

/// Text as a PDF string in Windows-1252 (what the standard fonts understand).
fn pdf_str(s: &str) -> String {
    let mut o = String::from("(");
    for c in s.chars() {
        let b = cp1252_byte(c).unwrap_or(b'?');
        match b {
            b'(' | b')' | b'\\' => {
                o.push('\\');
                o.push(b as char);
            }
            0x20..=0x7E => o.push(b as char),
            _ => o.push_str(&format!("\\{:03o}", b)),
        }
    }
    o.push(')');
    o
}

/// Rough width of Helvetica text (good enough to cut long lines).
fn approx_width(s: &str, size: f32) -> f32 {
    s.chars().map(|c| if c.is_uppercase() { 0.66 } else if " il.,;:'!|".contains(c) { 0.28 } else { 0.53 }).sum::<f32>() * size
}

fn fit(s: &str, size: f32, max: f32) -> String {
    if approx_width(s, size) <= max {
        return s.to_string();
    }
    let mut out = String::new();
    for c in s.chars() {
        if approx_width(&format!("{out}{c}…"), size) > max {
            break;
        }
        out.push(c);
    }
    format!("{}…", out.trim_end())
}

/// Build the PDF. `title` goes on top of the first page, `footer` on every page.
pub fn songbook(title: &str, subtitle: &str, rows: &[Row], footer: &str) -> Vec<u8> {
    // lay out the pages: one content stream each
    let mut pages: Vec<String> = vec![];
    let mut cur = String::new();
    let mut y = H - MARGIN;
    let mut page_no = 1;
    let start_page = |cur: &mut String, y: &mut f32, first: bool| {
        *y = H - MARGIN;
        if first {
            cur.push_str(&format!("BT /F2 22 Tf {MARGIN} {} Td {} Tj ET\n", *y - 22.0, pdf_str(title)));
            cur.push_str(&format!("BT /F1 10 Tf 0.4 g {MARGIN} {} Td {} Tj ET 0 g\n", *y - 40.0, pdf_str(subtitle)));
            *y -= 64.0;
        }
    };
    start_page(&mut cur, &mut y, true);
    let mut last_letter: Option<char> = None;
    let col_title = MARGIN + 190.0;
    let col_extra = W - MARGIN;
    for r in rows {
        let letter = r.artist.chars().next().map(|c| c.to_uppercase().next().unwrap_or(c)).unwrap_or('#');
        let new_letter = last_letter != Some(letter);
        let need = if new_letter { LINE * 2.4 } else { LINE };
        if y - need < MARGIN + 20.0 {
            cur.push_str(&format!("BT /F1 9 Tf 0.5 g {MARGIN} {} Td {} Tj ET 0 g\n", MARGIN - 20.0, pdf_str(footer)));
            cur.push_str(&format!("BT /F1 9 Tf 0.5 g {} {} Td {} Tj ET 0 g\n", W - MARGIN - 20.0, MARGIN - 20.0, pdf_str(&page_no.to_string())));
            pages.push(std::mem::take(&mut cur));
            page_no += 1;
            start_page(&mut cur, &mut y, false);
        }
        if new_letter {
            y -= LINE * 1.4;
            cur.push_str(&format!("BT /F2 13 Tf 0.85 0.25 0.45 rg {MARGIN} {y} Td {} Tj ET 0 g\n", pdf_str(&letter.to_string())));
            cur.push_str(&format!("0.85 0.85 0.85 RG 0.5 w {MARGIN} {} m {} {} l S\n", y - 4.0, W - MARGIN, y - 4.0));
            last_letter = Some(letter);
        }
        y -= LINE;
        cur.push_str(&format!("BT /F2 10 Tf {MARGIN} {y} Td {} Tj ET\n", pdf_str(&fit(&r.artist, 10.0, 180.0))));
        let extra_w = approx_width(&r.extra, 9.0);
        cur.push_str(&format!("BT /F1 10 Tf {col_title} {y} Td {} Tj ET\n", pdf_str(&fit(&r.title, 10.0, col_extra - col_title - extra_w - 12.0))));
        if !r.extra.is_empty() {
            cur.push_str(&format!("BT /F1 9 Tf 0.45 g {} {y} Td {} Tj ET 0 g\n", col_extra - extra_w, pdf_str(&r.extra)));
        }
    }
    cur.push_str(&format!("BT /F1 9 Tf 0.5 g {MARGIN} {} Td {} Tj ET 0 g\n", MARGIN - 20.0, pdf_str(footer)));
    cur.push_str(&format!("BT /F1 9 Tf 0.5 g {} {} Td {} Tj ET 0 g\n", W - MARGIN - 20.0, MARGIN - 20.0, pdf_str(&page_no.to_string())));
    pages.push(cur);

    // objects: 1 catalog, 2 pages, 3 font regular, 4 font bold, then (page, content) pairs
    let mut objs: Vec<String> = vec![];
    let n = pages.len();
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 5 + i * 2)).collect();
    objs.push("<< /Type /Catalog /Pages 2 0 R >>".into());
    objs.push(format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")));
    objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into());
    objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".into());
    for (i, content) in pages.iter().enumerate() {
        objs.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {W} {H}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {} 0 R >>",
            6 + i * 2
        ));
        objs.push(format!("<< /Length {} >>\nstream\n{content}endstream", content.len()));
    }
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = vec![];
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for off in offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_a_valid_looking_pdf() {
        let rows: Vec<Row> = (0..120).map(|i| Row { artist: format!("Artista {}", (b'A' + (i / 10) as u8) as char), title: format!("Canción nº {i} (ñ)"), extra: "2024 · Español".into() }).collect();
        let pdf = songbook("Cancionero", "120 canciones", &rows, "UltraStarT");
        let s = String::from_utf8_lossy(&pdf);
        assert!(s.starts_with("%PDF-1.4") && s.trim_end().ends_with("%%EOF"));
        assert!(s.matches("/Type /Page ").count() >= 3, "several pages");
        // the xref offset points at "xref"
        let sx = s.rfind("startxref\n").unwrap();
        let off: usize = s[sx + 10..].lines().next().unwrap().trim().parse().unwrap();
        assert_eq!(&pdf[off..off + 4], b"xref");
        assert!(pdf_str("ñ(").contains("\\361\\("));
    }
}
