// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! A small Office Open XML spreadsheet writer (`.xlsx`) for the material take-off and the
//! datasheet (Plan-2 G.2, G.3): text and numbers in plain cells, a bold header style, column
//! widths from the content. Written from the published ECMA-376 part layout (a zip of the
//! workbook, its sheets, styles and the package relationships); inline strings, so there is no
//! shared-string table. No dependency beyond the workspace's `zip`.

use std::io::{Cursor, Write};

/// One cell.
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Empty,
    Text(String),
    Num(f64),
    /// Bold text (headers).
    Head(String),
}

impl From<&str> for Cell {
    fn from(s: &str) -> Self {
        Cell::Text(s.to_string())
    }
}

impl From<String> for Cell {
    fn from(s: String) -> Self {
        Cell::Text(s)
    }
}

impl From<f64> for Cell {
    fn from(x: f64) -> Self {
        if x.is_finite() { Cell::Num(x) } else { Cell::Empty }
    }
}

/// One worksheet.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub name: String,
    pub rows: Vec<Vec<Cell>>,
}

/// At most this many rows and columns (Excel's own limits are far above; a hostile document
/// cannot make a huge file).
pub const MAX_ROWS: usize = 100_000;
pub const MAX_COLS: usize = 256;

/// `A`, `B`, … `Z`, `AA`, … for column `i` (from 0).
pub fn column(mut i: usize) -> String {
    let mut s = Vec::new();
    loop {
        s.push(b'A' + (i % 26) as u8);
        if i < 26 {
            break;
        }
        i = i / 26 - 1;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

/// Text made safe for XML 1.0 (escaped; control characters other than tab and newline dropped).
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 || c == '\u{fffe}' || c == '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}

/// A sheet name Excel accepts: at most 31 characters, none of `[]:*?/\`, unique.
fn sheet_name(name: &str, taken: &[String]) -> String {
    let clean: String = name.chars().filter(|c| !"[]:*?/\\".contains(*c) && !c.is_control()).take(31).collect();
    let base = if clean.trim().is_empty() { "Sheet".to_string() } else { clean };
    let mut n = base.clone();
    let mut k = 2;
    while taken.iter().any(|t| t.eq_ignore_ascii_case(&n)) {
        let suffix = format!(" {k}");
        n = format!("{}{suffix}", base.chars().take(31 - suffix.len()).collect::<String>());
        k += 1;
    }
    n
}

fn sheet_xml(sheet: &Sheet) -> String {
    let rows = &sheet.rows[..sheet.rows.len().min(MAX_ROWS)];
    // Widths from the longest text in each column (characters, 8 … 60).
    let ncol = rows.iter().map(|r| r.len().min(MAX_COLS)).max().unwrap_or(0);
    let mut widths = vec![8usize; ncol];
    for r in rows {
        for (i, c) in r.iter().take(MAX_COLS).enumerate() {
            let w = match c {
                Cell::Text(t) | Cell::Head(t) => t.chars().count() + 2,
                Cell::Num(x) => format!("{x}").len() + 2,
                Cell::Empty => 0,
            };
            if let Some(slot) = widths.get_mut(i) {
                *slot = (*slot).max(w.min(60));
            }
        }
    }
    let mut x = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
    );
    if ncol > 0 {
        x.push_str("<cols>");
        for (i, w) in widths.iter().enumerate() {
            x.push_str(&format!(r#"<col min="{0}" max="{0}" width="{w}" customWidth="1"/>"#, i + 1));
        }
        x.push_str("</cols>");
    }
    x.push_str("<sheetData>");
    for (ri, r) in rows.iter().enumerate() {
        x.push_str(&format!(r#"<row r="{}">"#, ri + 1));
        for (ci, c) in r.iter().take(MAX_COLS).enumerate() {
            let at = format!("{}{}", column(ci), ri + 1);
            match c {
                Cell::Empty => {}
                Cell::Num(v) => x.push_str(&format!(r#"<c r="{at}"><v>{v}</v></c>"#)),
                Cell::Text(t) => x.push_str(&format!(r#"<c r="{at}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#, escape(t))),
                Cell::Head(t) => x.push_str(&format!(r#"<c r="{at}" s="1" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#, escape(t))),
            }
        }
        x.push_str("</row>");
    }
    x.push_str("</sheetData></worksheet>");
    x
}

/// The workbook as `.xlsx` bytes.
pub fn write(sheets: &[Sheet]) -> Result<Vec<u8>, String> {
    let sheets: Vec<&Sheet> = sheets.iter().take(64).collect();
    let mut names: Vec<String> = Vec::new();
    for s in &sheets {
        let n = sheet_name(&s.name, &names);
        names.push(n);
    }
    let n = sheets.len().max(1);
    let mut types = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>"#,
    );
    let mut book = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>"#,
    );
    let mut rels = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    );
    for i in 1..=n {
        let name = names.get(i - 1).cloned().unwrap_or_else(|| "Sheet1".into());
        types.push_str(&format!(
            r#"<Override PartName="/xl/worksheets/sheet{i}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#
        ));
        book.push_str(&format!(r#"<sheet name="{}" sheetId="{i}" r:id="rId{i}"/>"#, escape(&name)));
        rels.push_str(&format!(
            r#"<Relationship Id="rId{i}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{i}.xml"/>"#
        ));
    }
    types.push_str("</Types>");
    book.push_str("</sheets></workbook>");
    rels.push_str(&format!(
        r#"<Relationship Id="rId{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#,
        n + 1
    ));
    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
    let styles = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#;
    let empty = Sheet::default();
    let mut parts: Vec<(String, String)> = vec![
        ("[Content_Types].xml".into(), types),
        ("_rels/.rels".into(), root_rels.into()),
        ("xl/workbook.xml".into(), book),
        ("xl/_rels/workbook.xml.rels".into(), rels),
        ("xl/styles.xml".into(), styles.into()),
    ];
    for i in 0..n {
        parts.push((format!("xl/worksheets/sheet{}.xml", i + 1), sheet_xml(sheets.get(i).copied().unwrap_or(&empty))));
    }
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).last_modified_time(zip::DateTime::default());
    for (name, body) in parts {
        zip.start_file(name.as_str(), opts).map_err(|e| e.to_string())?;
        zip.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
    }
    zip.finish().map(Cursor::into_inner).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn columns_and_names() {
        assert_eq!(column(0), "A");
        assert_eq!(column(25), "Z");
        assert_eq!(column(26), "AA");
        assert_eq!(column(27), "AB");
        assert_eq!(column(701), "ZZ");
        assert_eq!(column(702), "AAA");
        assert_eq!(escape("a<b & \"c\"\u{1}"), "a&lt;b &amp; &quot;c&quot;");
        let taken = vec!["MTO".to_string()];
        assert_eq!(sheet_name("mto", &taken), "mto 2");
        assert_eq!(sheet_name("a/b[c]", &[]), "abc");
        assert_eq!(sheet_name(&"x".repeat(40), &[]).len(), 31);
    }

    #[test]
    fn a_workbook_is_a_zip_of_the_parts() {
        let sheet = Sheet {
            name: "MTO".into(),
            rows: vec![vec![Cell::Head("A".into()), Cell::Head("B".into())], vec![Cell::from("plate"), Cell::from(12.5)]],
        };
        let bytes = write(&[sheet]).unwrap();
        let mut z = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let names: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().unwrap().to_string()).collect();
        for part in
            ["[Content_Types].xml", "_rels/.rels", "xl/workbook.xml", "xl/_rels/workbook.xml.rels", "xl/styles.xml", "xl/worksheets/sheet1.xml"]
        {
            assert!(names.iter().any(|n| n == part), "{part} in {names:?}");
        }
        let mut s = String::new();
        z.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut s).unwrap();
        assert!(s.contains(r#"<c r="B2"><v>12.5</v></c>"#), "{s}");
        assert!(s.contains(r#"<c r="A1" s="1" t="inlineStr"><is><t xml:space="preserve">A</t></is></c>"#), "{s}");
    }
}
