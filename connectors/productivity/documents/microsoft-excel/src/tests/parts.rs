// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use crate::address::{Cell, Rect, Target, column_name, split_sheet, target};

#[test]
fn columns_are_named_as_excel_names_them() {
    for (col, name) in [
        (1, "A"),
        (26, "Z"),
        (27, "AA"),
        (52, "AZ"),
        (703, "AAA"),
        (16_384, "XFD"),
    ] {
        assert_eq!(column_name(col), name);
        let rect = crate::address::rect(&format!("{name}1")).expect(name);
        assert_eq!(rect.first.col, col);
    }
}

#[test]
fn addresses_name_cells_lines_and_names() {
    let rect = |a: (u32, u32), b: (u32, u32)| Rect {
        first: Cell { col: a.0, row: a.1 },
        last: Cell { col: b.0, row: b.1 },
    };
    assert_eq!(target("$B$2"), Some(Target::Cells(rect((2, 2), (2, 2)))));
    assert_eq!(target("a1:d20"), Some(Target::Cells(rect((1, 1), (4, 20)))));
    assert_eq!(target("a:c"), Some(Target::Lines("A:C".into())));
    assert_eq!(target("2:5"), Some(Target::Lines("2:5".into())));
    assert_eq!(
        target("Tax_Rate.2026"),
        Some(Target::Name("Tax_Rate.2026".into()))
    );
    assert_eq!(target("AAAA:B"), None);
    assert_eq!(target("A1 B2"), None);
    assert_eq!(
        split_sheet("'Bob''s data'!A1"),
        (Some("Bob's data".into()), "A1".into())
    );
    assert_eq!(
        split_sheet(" Orders ! B2 "),
        (Some("Orders".into()), "B2".into())
    );
    assert_eq!(split_sheet("B2"), (None, "B2".into()));
    assert_eq!(rect((2, 2), (4, 9)).a1(), "B2:D9");
    assert_eq!(
        rect((2, 2), (4, 9)).window(7, 5),
        Some(rect((2, 9), (4, 9)))
    );
    assert_eq!(rect((2, 2), (4, 9)).window(8, 5), None);
    assert_eq!(Rect::sized(Cell::A1, usize::MAX, 1), None);
    assert_eq!(Rect::sized(Cell { col: 1, row: 2 }, 1_048_576, 1), None);
    assert_eq!(Rect::sized(Cell { col: 2, row: 1 }, 1, 16_384), None);
    assert_eq!(
        Rect::sized(Cell { col: 1, row: 2 }, 1, 1),
        Some(rect((1, 2), (1, 2)))
    );
}

/// The entries of a stored ZIP archive: (name, contents), each checked
/// against its checksum and its directory record.
fn entries(zip: &[u8]) -> Vec<(String, String)> {
    let u16_at = |at: usize| usize::from(u16::from_le_bytes([zip[at], zip[at + 1]]));
    let u32_at = |at: usize| u32::from_le_bytes([zip[at], zip[at + 1], zip[at + 2], zip[at + 3]]);
    let end = zip.len() - 22;
    assert_eq!(u32_at(end), 0x0605_4b50);
    let count = u16_at(end + 10);
    let mut record = usize::try_from(u32_at(end + 16)).unwrap();
    let mut out = Vec::new();
    for _ in 0..count {
        assert_eq!(u32_at(record), 0x0201_4b50);
        let local = usize::try_from(u32_at(record + 42)).unwrap();
        assert_eq!(u32_at(local), 0x0403_4b50);
        assert_eq!(u16_at(local + 8), 0, "stored");
        let size = usize::try_from(u32_at(local + 18)).unwrap();
        let name_len = u16_at(local + 26);
        let name = String::from_utf8(zip[local + 30..local + 30 + name_len].to_vec()).unwrap();
        let start = local + 30 + name_len + u16_at(local + 28);
        let data = &zip[start..start + size];
        assert_eq!(u32_at(local + 14), crate::xlsx::crc32(data), "{name}");
        assert_eq!(u32_at(record + 16), u32_at(local + 14));
        out.push((name, String::from_utf8(data.to_vec()).unwrap()));
        record += 46 + u16_at(record + 28);
    }
    out
}

#[test]
fn a_new_workbook_is_an_open_xml_package_with_its_sheets_named() {
    let files = entries(&crate::xlsx::workbook(&["Deals", "Q&A <\"1\"> 'x'"]));
    let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "[Content_Types].xml",
            "_rels/.rels",
            "xl/workbook.xml",
            "xl/_rels/workbook.xml.rels",
            "xl/styles.xml",
            "xl/worksheets/sheet1.xml",
            "xl/worksheets/sheet2.xml",
        ]
    );
    let book = &files[2].1;
    assert!(book.contains(r#"<sheet name="Deals" sheetId="1" r:id="rId1"/>"#));
    assert!(book.contains(
        r#"<sheet name="Q&amp;A &lt;&quot;1&quot;&gt; &apos;x&apos;" sheetId="2" r:id="rId2"/>"#
    ));
    assert!(files[3].1.contains(r#"Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles""#));
    assert!(
        files[0]
            .1
            .contains(r#"PartName="/xl/worksheets/sheet2.xml""#)
    );
    assert_eq!(crate::xlsx::crc32(b"123456789"), 0xCBF4_3926);
}

/// Writes a new workbook for a look in a spreadsheet program (run on
/// purpose: `EXCEL_XLSX=<file> cargo test -p microsoft-excel -- --ignored`).
#[test]
#[ignore = "writes a sample workbook"]
fn write_a_sample_workbook() {
    let path = std::env::var("EXCEL_XLSX").expect("EXCEL_XLSX");
    std::fs::write(path, crate::xlsx::workbook(&["Deals", "Q&A"])).unwrap();
}
