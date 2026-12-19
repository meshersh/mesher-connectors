// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! An empty `.xlsx` workbook with named worksheets: the smallest Office
//! Open XML package Excel opens (content types, relationships, a workbook
//! part, one part per sheet and a default style sheet), in a ZIP archive
//! whose entries are stored uncompressed.

use std::fmt::Write as _;

/// The spreadsheet namespace of every workbook part.
const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";

/// The relationships namespace.
const RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// The package relationships namespace.
const PACKAGE_RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

/// The XML declaration every part starts with.
const DECLARATION: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;

/// The default style sheet: one font, the two fills Excel needs, one
/// border and the Normal style.
const STYLES: &str = concat!(
    r#"<fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts>"#,
    r#"<fills count="2"><fill><patternFill patternType="none"/></fill>"#,
    r#"<fill><patternFill patternType="gray125"/></fill></fills>"#,
    r#"<borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>"#,
    r#"<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>"#,
    r#"<cellXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/></cellXfs>"#,
    r#"<cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles>"#,
);

/// The bytes of an `.xlsx` workbook whose worksheets are `sheets`, in
/// order, all empty.
pub(crate) fn workbook(sheets: &[&str]) -> Vec<u8> {
    let mut types = format!(
        "{DECLARATION}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
         <Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>"
    );
    let mut book = format!("{DECLARATION}<workbook xmlns=\"{MAIN}\" xmlns:r=\"{RELS}\"><sheets>");
    let mut links = format!("{DECLARATION}<Relationships xmlns=\"{PACKAGE_RELS}\">");
    let mut parts = Vec::new();
    for (at, name) in sheets.iter().enumerate() {
        let n = at + 1;
        let _ = write!(
            types,
            "<Override PartName=\"/xl/worksheets/sheet{n}.xml\" \
             ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"
        );
        let _ = write!(
            book,
            "<sheet name=\"{}\" sheetId=\"{n}\" r:id=\"rId{n}\"/>",
            escape(name)
        );
        let _ = write!(
            links,
            "<Relationship Id=\"rId{n}\" Type=\"{RELS}/worksheet\" Target=\"worksheets/sheet{n}.xml\"/>"
        );
        parts.push((
            format!("xl/worksheets/sheet{n}.xml"),
            format!("{DECLARATION}<worksheet xmlns=\"{MAIN}\"><sheetData/></worksheet>"),
        ));
    }
    let styles_id = sheets.len() + 1;
    let _ = write!(
        links,
        "<Relationship Id=\"rId{styles_id}\" Type=\"{RELS}/styles\" Target=\"styles.xml\"/></Relationships>"
    );
    types.push_str("</Types>");
    book.push_str("</sheets></workbook>");
    let root = format!(
        "{DECLARATION}<Relationships xmlns=\"{PACKAGE_RELS}\">\
         <Relationship Id=\"rId1\" Type=\"{RELS}/officeDocument\" Target=\"xl/workbook.xml\"/>\
         </Relationships>"
    );
    let mut files = vec![
        ("[Content_Types].xml".to_owned(), types),
        ("_rels/.rels".to_owned(), root),
        ("xl/workbook.xml".to_owned(), book),
        ("xl/_rels/workbook.xml.rels".to_owned(), links),
        (
            "xl/styles.xml".to_owned(),
            format!("{DECLARATION}<styleSheet xmlns=\"{MAIN}\">{STYLES}</styleSheet>"),
        ),
    ];
    files.append(&mut parts);
    zip(&files)
}

/// `text` with XML's special characters escaped.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

/// The DOS date entries carry: 2026-01-01.
const DOS_DATE: u16 = ((2026 - 1980) << 9) | (1 << 5) | 1;

/// A ZIP archive of `files` (name, contents), stored uncompressed.
fn zip(files: &[(String, String)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut directory = Vec::new();
    for (name, contents) in files {
        let offset = len32(out.len());
        let crc = crc32(contents.as_bytes());
        let size = len32(contents.len());
        let name_len = len16(name.len());
        out.extend_from_slice(&0x0403_4b50_u32.to_le_bytes());
        entry_head(&mut out, crc, size, name_len);
        out.extend_from_slice(&0_u16.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(contents.as_bytes());
        directory.extend_from_slice(&0x0201_4b50_u32.to_le_bytes());
        directory.extend_from_slice(&20_u16.to_le_bytes());
        entry_head(&mut directory, crc, size, name_len);
        for field in [0_u16; 4] {
            directory.extend_from_slice(&field.to_le_bytes());
        }
        directory.extend_from_slice(&0_u32.to_le_bytes());
        directory.extend_from_slice(&offset.to_le_bytes());
        directory.extend_from_slice(name.as_bytes());
    }
    let start = len32(out.len());
    let size = len32(directory.len());
    let count = len16(files.len());
    out.append(&mut directory);
    out.extend_from_slice(&0x0605_4b50_u32.to_le_bytes());
    for field in [0, 0, count, count] {
        out.extend_from_slice(&field.to_le_bytes());
    }
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&start.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out
}

/// What a local entry and its directory record share: version 2.0, no
/// flags, stored, the date, the checksum, both sizes and the name's length.
fn entry_head(out: &mut Vec<u8>, crc: u32, size: u32, name_len: u16) {
    for field in [20_u16, 0, 0, 0, DOS_DATE] {
        out.extend_from_slice(&field.to_le_bytes());
    }
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&name_len.to_le_bytes());
}

/// `len` as a ZIP field: workbooks of a few kilobytes always fit.
fn len32(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}

/// `len` as a 16-bit ZIP field: names and entry counts always fit.
fn len16(len: usize) -> u16 {
    u16::try_from(len).unwrap_or(u16::MAX)
}

/// The CRC-32 (IEEE) of `bytes`.
pub(crate) fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}
