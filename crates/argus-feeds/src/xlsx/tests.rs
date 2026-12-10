use std::io::{Cursor, Write};

use quick_xml::escape::escape;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::*;

const MAIN_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const RELATIONSHIP_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn package(parts: &[(&str, &str)]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in parts {
        writer
            .start_file(*name, SimpleFileOptions::default())
            .unwrap();
        writer.write_all(content.as_bytes()).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

// text cells go through shared strings and numbers stay numeric, like excel exports
pub(crate) fn workbook(rows: &[&[&str]]) -> Vec<u8> {
    let mut shared = String::new();
    let mut count = 0;
    let mut cells = String::new();
    for (row_index, row) in rows.iter().enumerate() {
        let number = row_index + 1;
        cells.push_str(&format!(r#"<row r="{number}">"#));
        for (column, value) in row.iter().enumerate() {
            let reference = format!("{}{number}", column_name(column));
            if value.is_empty() {
                continue;
            } else if value.parse::<f64>().is_ok() {
                cells.push_str(&format!(r#"<c r="{reference}"><v>{value}</v></c>"#));
            } else {
                cells.push_str(&format!(r#"<c r="{reference}" t="s"><v>{count}</v></c>"#));
                shared.push_str(&format!("<si><t>{}</t></si>", escape(*value)));
                count += 1;
            }
        }
        cells.push_str("</row>");
    }

    single_sheet(&sheet(&cells), Some(&strings(&shared)))
}

fn single_sheet(sheet: &str, shared: Option<&str>) -> Vec<u8> {
    let workbook = workbook_xml(&[("rId1", "data")]);
    let relationships = relationships_xml(&[("rId1", "worksheets/sheet1.xml")]);
    let mut parts = vec![
        (WORKBOOK_PART, workbook.as_str()),
        (WORKBOOK_RELATIONSHIPS_PART, relationships.as_str()),
        ("xl/worksheets/sheet1.xml", sheet),
    ];
    if let Some(shared) = shared {
        parts.push((SHARED_STRINGS_PART, shared));
    }
    package(&parts)
}

fn workbook_xml(sheets: &[(&str, &str)]) -> String {
    let entries: String = sheets
        .iter()
        .enumerate()
        .map(|(index, (id, name))| {
            format!(
                r#"<sheet name="{name}" sheetId="{}" r:id="{id}"/>"#,
                index + 1
            )
        })
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="{MAIN_NS}" xmlns:r="{RELATIONSHIP_NS}"><sheets>{entries}</sheets></workbook>"#
    )
}

fn relationships_xml(targets: &[(&str, &str)]) -> String {
    let entries: String = targets
        .iter()
        .map(|(id, target)| {
            format!(
                r#"<Relationship Id="{id}" Type="{RELATIONSHIP_NS}/worksheet" Target="{target}"/>"#
            )
        })
        .collect();
    format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{entries}</Relationships>"#
    )
}

fn sheet(rows: &str) -> String {
    format!(r#"<worksheet xmlns="{MAIN_NS}"><sheetData>{rows}</sheetData></worksheet>"#)
}

fn strings(items: &str) -> String {
    format!(r#"<sst xmlns="{MAIN_NS}">{items}</sst>"#)
}

fn column_name(index: usize) -> String {
    let mut name = Vec::new();
    let mut rest = index + 1;
    while rest > 0 {
        name.push(b'A' + ((rest - 1) % 26) as u8);
        rest = (rest - 1) / 26;
    }
    name.reverse();
    String::from_utf8(name).unwrap()
}

fn rows(values: &[&[&str]]) -> Vec<Row> {
    values
        .iter()
        .map(|row| row.iter().map(|value| value.to_string()).collect())
        .collect()
}

fn parse_reason(result: Result<Vec<Row>, FeedError>) -> String {
    match result {
        Err(FeedError::Parse(reason)) => reason,
        other => panic!("expected a parse error, got {other:?}"),
    }
}

#[test]
fn reads_text_and_numbers_by_column() {
    let body = workbook(&[
        &["Date", "NAV", "Shares Outstanding"],
        &["08-Dec-2026", "724.538531", "1.061332116E9"],
    ]);

    assert_eq!(
        read_first_sheet(&body).unwrap(),
        rows(&[
            &["Date", "NAV", "Shares Outstanding"],
            &["08-Dec-2026", "724.538531", "1.061332116E9"],
        ])
    );
}

#[test]
fn keeps_column_positions_around_gaps() {
    let body = single_sheet(
        &sheet(r#"<row r="1"><c r="A1"><v>1</v></c><c r="D1"><v>4</v></c></row>"#),
        None,
    );

    assert_eq!(
        read_first_sheet(&body).unwrap(),
        rows(&[&["1", "", "", "4"]])
    );
}

#[test]
fn cells_without_reference_follow_the_previous_one() {
    let body = single_sheet(
        &sheet(r#"<row><c r="B1"><v>2</v></c><c><v>3</v></c></row>"#),
        None,
    );

    assert_eq!(read_first_sheet(&body).unwrap(), rows(&[&["", "2", "3"]]));
}

#[test]
fn skips_empty_rows_and_styled_empty_cells() {
    let body = single_sheet(
        &sheet(concat!(
            r#"<row r="1"/>"#,
            r#"<row r="2"><c r="A2" s="3"/><c r="B2" s="3"></c></row>"#,
            r#"<row r="4"><c r="A4" s="3"/><c r="B4"><v>7</v></c></row>"#,
        )),
        None,
    );

    assert_eq!(read_first_sheet(&body).unwrap(), rows(&[&["", "7"]]));
}

#[test]
fn shared_strings_join_runs_resolve_entities_and_skip_phonetic_hints() {
    let body = single_sheet(
        &sheet(
            r#"<row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c><c r="C1" t="s"><v>2</v></c></row>"#,
        ),
        Some(&strings(concat!(
            r#"<si><r><t>S&amp;P</t></r><r><rPr><b/></rPr><t xml:space="preserve"> 500 </t></r><rPh sb="0" eb="1"><t>hint</t></rPh></si>"#,
            r#"<si><t>&#38;&lt;&#x41;</t></si>"#,
            r#"<si/>"#,
        ))),
    );

    assert_eq!(
        read_first_sheet(&body).unwrap(),
        rows(&[&["S&P 500 ", "&<A"]])
    );
}

#[test]
fn reads_inline_strings_and_cached_formula_results() {
    let body = single_sheet(
        &sheet(concat!(
            r#"<row r="1">"#,
            r#"<c r="A1" t="inlineStr"><is><t>inline</t></is></c>"#,
            r#"<c r="B1" t="str"><f>A1&amp;"!"</f><v>inline!</v></c>"#,
            r#"<c r="C1"><f>1+1</f><v>2</v></c>"#,
            r#"</row>"#,
        )),
        None,
    );

    assert_eq!(
        read_first_sheet(&body).unwrap(),
        rows(&[&["inline", "inline!", "2"]])
    );
}

#[test]
fn first_sheet_is_found_through_relationships() {
    let workbook = workbook_xml(&[("rId7", "prices"), ("rId1", "notes")]);
    let relationships = relationships_xml(&[
        ("rId1", "worksheets/sheet1.xml"),
        ("rId7", "/xl/worksheets/prices.xml"),
    ]);
    let body = package(&[
        (WORKBOOK_PART, &workbook),
        (WORKBOOK_RELATIONSHIPS_PART, &relationships),
        (
            "xl/worksheets/sheet1.xml",
            &sheet(r#"<row r="1"><c r="A1"><v>1</v></c></row>"#),
        ),
        (
            "xl/worksheets/prices.xml",
            &sheet(r#"<row r="1"><c r="A1"><v>7</v></c></row>"#),
        ),
    ]);

    assert_eq!(read_first_sheet(&body).unwrap(), rows(&[&["7"]]));
}

#[test]
fn bad_shared_string_index_is_an_error() {
    let body = single_sheet(
        &sheet(r#"<row r="1"><c r="A1" t="s"><v>5</v></c></row>"#),
        Some(&strings("<si><t>only</t></si>")),
    );

    assert_eq!(
        parse_reason(read_first_sheet(&body)),
        "shared string 5 does not exist"
    );
}

#[test]
fn html_page_is_not_a_workbook() {
    let reason = parse_reason(read_first_sheet(b"<!DOCTYPE html><html>verify</html>"));

    assert!(reason.starts_with("not an xlsx workbook"), "{reason}");
}

#[test]
fn missing_parts_are_reported() {
    let workbook = workbook_xml(&[("rId1", "data")]);
    let relationships = relationships_xml(&[("rId1", "worksheets/sheet1.xml")]);

    assert_eq!(
        parse_reason(read_first_sheet(&package(&[(WORKBOOK_PART, &workbook)]))),
        "workbook has no xl/_rels/workbook.xml.rels"
    );
    assert_eq!(
        parse_reason(read_first_sheet(&package(&[
            (WORKBOOK_PART, &workbook),
            (WORKBOOK_RELATIONSHIPS_PART, &relationships),
        ]))),
        "workbook has no xl/worksheets/sheet1.xml"
    );
}

#[test]
fn oversized_part_is_refused() {
    let body = workbook(&[&["Date", "NAV"]]);

    assert_eq!(
        parse_reason(read_first_sheet_within(&body, 100)),
        "xl/workbook.xml is larger than 100 bytes"
    );
}

#[test]
fn broken_xml_is_an_error() {
    let body = single_sheet(&sheet(r#"<row r="1"><c r="A1"><v>1</v></row>"#), None);
    let reason = parse_reason(read_first_sheet(&body));

    assert!(reason.starts_with("broken workbook xml"), "{reason}");
}

#[test]
fn sparse_far_right_cells_hit_the_cell_budget() {
    let rows_needed = MAX_CELLS / MAX_COLUMNS + 1;
    let last_column = column_name(MAX_COLUMNS - 1);
    let rows: String = (1..=rows_needed)
        .map(|number| format!(r#"<row><c r="{last_column}{number}"><v>1</v></c></row>"#))
        .collect();
    let body = single_sheet(&sheet(&rows), None);

    assert_eq!(
        parse_reason(read_first_sheet(&body)),
        format!("sheet has more than {MAX_CELLS} cells")
    );
}

#[test]
fn cells_beyond_the_column_limit_are_refused() {
    let body = single_sheet(&sheet(r#"<row><c r="IW1"><v>1</v></c></row>"#), None);

    assert_eq!(
        parse_reason(read_first_sheet(&body)),
        format!("cell IW1 is beyond column {MAX_COLUMNS}")
    );
}

#[test]
fn column_letters_map_to_indexes() {
    assert_eq!(column_index("A1").unwrap(), 0);
    assert_eq!(column_index("Z9").unwrap(), 25);
    assert_eq!(column_index("AA10").unwrap(), 26);
    assert_eq!(column_index("BA3").unwrap(), 52);
    assert_eq!(column_index("b2").unwrap(), 1);
    assert_eq!(column_index("IV1").unwrap(), 255);
    assert!(column_index("IW1").is_err());
    assert!(column_index("XFD1048576").is_err());
    assert!(column_index("123").is_err());
}

#[test]
fn test_builder_names_columns_like_excel() {
    assert_eq!(column_name(0), "A");
    assert_eq!(column_name(25), "Z");
    assert_eq!(column_name(26), "AA");
}
