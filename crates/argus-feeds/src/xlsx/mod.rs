use std::borrow::Cow;
use std::fmt::Display;
use std::io::{Cursor, Read};

use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesRef, BytesStart, BytesText, Event};
use quick_xml::{Reader, XmlVersion};
use zip::ZipArchive;
use zip::result::ZipError;

use crate::news::FeedError;

const MAX_PART_BYTES: u64 = 16 * 1024 * 1024;
const MAX_COLUMNS: usize = 256;
// padded slots across the sheet, so sparse far-right cells cannot exhaust memory
const MAX_CELLS: usize = 1_000_000;

const WORKBOOK_PART: &str = "xl/workbook.xml";
const WORKBOOK_RELATIONSHIPS_PART: &str = "xl/_rels/workbook.xml.rels";
const SHARED_STRINGS_PART: &str = "xl/sharedStrings.xml";

pub(crate) type Row = Vec<String>;

pub(crate) fn read_first_sheet(body: &[u8]) -> Result<Vec<Row>, FeedError> {
    read_first_sheet_within(body, MAX_PART_BYTES)
}

fn read_first_sheet_within(body: &[u8], max_part_bytes: u64) -> Result<Vec<Row>, FeedError> {
    let mut archive = ZipArchive::new(Cursor::new(body))
        .map_err(|error| parse_error(format!("not an xlsx workbook: {error}")))?;
    let mut part = |name: &str| read_part(&mut archive, name, max_part_bytes);

    let workbook = part(WORKBOOK_PART)?.ok_or_else(|| missing_part(WORKBOOK_PART))?;
    let relationships = part(WORKBOOK_RELATIONSHIPS_PART)?
        .ok_or_else(|| missing_part(WORKBOOK_RELATIONSHIPS_PART))?;
    let sheet_path = first_sheet_path(&workbook, &relationships)?;
    let shared = match part(SHARED_STRINGS_PART)? {
        Some(xml) => shared_strings(&xml)?,
        None => Vec::new(),
    };
    let sheet = part(&sheet_path)?.ok_or_else(|| missing_part(&sheet_path))?;

    sheet_rows(&sheet, &shared)
}

fn read_part(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    name: &str,
    max_bytes: u64,
) -> Result<Option<String>, FeedError> {
    let file = match archive.by_name(name) {
        Ok(file) => file,
        Err(ZipError::FileNotFound) => return Ok(None),
        Err(error) => return Err(parse_error(format!("cannot open {name}: {error}"))),
    };
    let too_large = || parse_error(format!("{name} is larger than {max_bytes} bytes"));
    if file.size() > max_bytes {
        return Err(too_large());
    }

    // the declared size can lie, so the cap also holds while inflating
    let mut bytes = Vec::new();
    file.take(max_bytes + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| parse_error(format!("cannot read {name}: {error}")))?;
    if bytes.len() as u64 > max_bytes {
        return Err(too_large());
    }

    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| parse_error(format!("{name} is not utf-8")))
}

fn first_sheet_path(workbook: &str, relationships: &str) -> Result<String, FeedError> {
    let id = first_sheet_id(workbook)?;
    let mut reader = xml_reader(relationships);
    loop {
        match reader.read_event().map_err(xml_error)? {
            Event::Start(element) | Event::Empty(element)
                if element.local_name().as_ref() == b"Relationship"
                    && attribute(&element, b"Id")?.as_deref() == Some(id.as_str()) =>
            {
                let target = attribute(&element, b"Target")?
                    .ok_or_else(|| parse_error(format!("relationship {id} has no target")))?;
                return Ok(part_path(&target));
            }
            Event::Eof => return Err(parse_error(format!("no relationship for sheet {id}"))),
            _ => {}
        }
    }
}

fn first_sheet_id(workbook: &str) -> Result<String, FeedError> {
    let mut reader = xml_reader(workbook);
    loop {
        match reader.read_event().map_err(xml_error)? {
            Event::Start(element) | Event::Empty(element)
                if element.local_name().as_ref() == b"sheet" =>
            {
                // the namespaced r:id attribute, not sheetId
                return attribute(&element, b"id")?
                    .ok_or_else(|| parse_error("first sheet has no relationship id"));
            }
            Event::Eof => return Err(parse_error("workbook lists no sheets")),
            _ => {}
        }
    }
}

fn part_path(target: &str) -> String {
    match target.strip_prefix('/') {
        Some(absolute) => absolute.to_string(),
        None => format!("xl/{target}"),
    }
}

fn shared_strings(xml: &str) -> Result<Vec<String>, FeedError> {
    let mut reader = xml_reader(xml);
    let mut strings = Vec::new();
    let mut text = RichText::default();
    loop {
        match reader.read_event().map_err(xml_error)? {
            Event::Start(element) => match element.local_name().as_ref() {
                b"si" => text = RichText::default(),
                name => text.open(name),
            },
            Event::Empty(element) if element.local_name().as_ref() == b"si" => {
                strings.push(String::new());
            }
            Event::End(element) => match element.local_name().as_ref() {
                b"si" => strings.push(std::mem::take(&mut text.value)),
                name => text.close(name),
            },
            Event::Text(content) => text.push(&decode_text(&content)?),
            Event::GeneralRef(reference) => text.push(&resolve_reference(&reference)?),
            Event::Eof => return Ok(strings),
            _ => {}
        }
    }
}

fn sheet_rows(xml: &str, shared: &[String]) -> Result<Vec<Row>, FeedError> {
    let mut reader = xml_reader(xml);
    let mut rows = Vec::new();
    let mut row = Row::new();
    let mut next_column = 0;
    let mut cell: Option<Cell> = None;
    let mut cells = 0;
    loop {
        match reader.read_event().map_err(xml_error)? {
            Event::Start(element) => match element.local_name().as_ref() {
                b"row" => {
                    row = Row::new();
                    next_column = 0;
                }
                b"c" => {
                    let started = Cell::start(&element, next_column)?;
                    next_column = started.column + 1;
                    cell = Some(started);
                }
                name => {
                    if let Some(cell) = cell.as_mut() {
                        cell.open(name);
                    }
                }
            },
            Event::Empty(element) if element.local_name().as_ref() == b"c" => {
                next_column = Cell::start(&element, next_column)?.column + 1;
            }
            Event::End(element) => match element.local_name().as_ref() {
                b"row" => {
                    if row.iter().any(|value| !value.is_empty()) {
                        cells += row.len();
                        if cells > MAX_CELLS {
                            return Err(parse_error(format!(
                                "sheet has more than {MAX_CELLS} cells"
                            )));
                        }
                        rows.push(std::mem::take(&mut row));
                    }
                }
                b"c" => {
                    if let Some(finished) = cell.take() {
                        let column = finished.column;
                        place(&mut row, column, finished.resolve(shared)?);
                    }
                }
                name => {
                    if let Some(cell) = cell.as_mut() {
                        cell.close(name);
                    }
                }
            },
            Event::Text(content) => {
                if let Some(cell) = cell.as_mut() {
                    cell.push(&decode_text(&content)?);
                }
            }
            Event::GeneralRef(reference) => {
                if let Some(cell) = cell.as_mut() {
                    cell.push(&resolve_reference(&reference)?);
                }
            }
            Event::Eof => return Ok(rows),
            _ => {}
        }
    }
}

// text runs of a shared or inline string, without phonetic hints
#[derive(Default)]
struct RichText {
    value: String,
    in_text: bool,
    in_phonetic: bool,
}

impl RichText {
    fn open(&mut self, name: &[u8]) {
        match name {
            b"t" => self.in_text = true,
            b"rPh" => self.in_phonetic = true,
            _ => {}
        }
    }

    fn close(&mut self, name: &[u8]) {
        match name {
            b"t" => self.in_text = false,
            b"rPh" => self.in_phonetic = false,
            _ => {}
        }
    }

    fn push(&mut self, text: &str) {
        if self.in_text && !self.in_phonetic {
            self.value.push_str(text);
        }
    }
}

struct Cell {
    column: usize,
    kind: Option<String>,
    value: String,
    in_value: bool,
    inline: Option<RichText>,
}

impl Cell {
    fn start(element: &BytesStart, next_column: usize) -> Result<Self, FeedError> {
        let column = match attribute(element, b"r")? {
            Some(reference) => column_index(&reference)?,
            None => next_column,
        };
        if column >= MAX_COLUMNS {
            return Err(parse_error(format!("cell beyond column {MAX_COLUMNS}")));
        }

        Ok(Self {
            column,
            kind: attribute(element, b"t")?,
            value: String::new(),
            in_value: false,
            inline: None,
        })
    }

    fn open(&mut self, name: &[u8]) {
        match (name, self.inline.as_mut()) {
            (b"v", None) => self.in_value = true,
            (b"is", None) => self.inline = Some(RichText::default()),
            (_, Some(inline)) => inline.open(name),
            _ => {}
        }
    }

    fn close(&mut self, name: &[u8]) {
        match (name, self.inline.as_mut()) {
            (b"v", _) => self.in_value = false,
            (_, Some(inline)) => inline.close(name),
            _ => {}
        }
    }

    fn push(&mut self, text: &str) {
        match self.inline.as_mut() {
            Some(inline) => inline.push(text),
            None if self.in_value => self.value.push_str(text),
            None => {}
        }
    }

    fn resolve(self, shared: &[String]) -> Result<String, FeedError> {
        match self.kind.as_deref() {
            Some("s") => {
                let index: usize =
                    self.value.trim().parse().map_err(|_| {
                        parse_error(format!("bad shared string index {}", self.value))
                    })?;
                shared
                    .get(index)
                    .cloned()
                    .ok_or_else(|| parse_error(format!("shared string {index} does not exist")))
            }
            Some("inlineStr") => Ok(self.inline.map(|inline| inline.value).unwrap_or_default()),
            _ => Ok(self.value),
        }
    }
}

fn column_index(reference: &str) -> Result<usize, FeedError> {
    let beyond = || parse_error(format!("cell {reference} is beyond column {MAX_COLUMNS}"));
    let mut index = 0;
    for letter in reference.bytes().take_while(u8::is_ascii_alphabetic) {
        index = index * 26 + usize::from(letter.to_ascii_uppercase() - b'A') + 1;
        if index > MAX_COLUMNS {
            return Err(beyond());
        }
    }
    index
        .checked_sub(1)
        .ok_or_else(|| parse_error(format!("bad cell reference {reference}")))
}

fn place(row: &mut Row, column: usize, value: String) {
    if value.is_empty() {
        return;
    }
    if row.len() <= column {
        row.resize(column + 1, String::new());
    }
    row[column] = value;
}

fn attribute(element: &BytesStart, local_name: &[u8]) -> Result<Option<String>, FeedError> {
    for attribute in element.attributes() {
        let attribute = attribute.map_err(xml_error)?;
        if attribute.key.local_name().as_ref() == local_name {
            let value = attribute
                .normalized_value(XmlVersion::Implicit1_0)
                .map_err(xml_error)?;
            return Ok(Some(value.into_owned()));
        }
    }
    Ok(None)
}

fn xml_reader(xml: &str) -> Reader<&[u8]> {
    Reader::from_str(xml.trim_start_matches('\u{feff}'))
}

fn decode_text<'a>(content: &BytesText<'a>) -> Result<Cow<'a, str>, FeedError> {
    content.xml10_content().map_err(xml_error)
}

fn resolve_reference(reference: &BytesRef) -> Result<String, FeedError> {
    let name = reference.decode().map_err(xml_error)?;
    if let Some(text) = resolve_predefined_entity(&name) {
        return Ok(text.to_string());
    }
    match reference.resolve_char_ref().map_err(xml_error)? {
        Some(character) => Ok(character.to_string()),
        None => Ok(format!("&{name};")),
    }
}

fn missing_part(name: &str) -> FeedError {
    parse_error(format!("workbook has no {name}"))
}

fn xml_error(error: impl Display) -> FeedError {
    parse_error(format!("broken workbook xml: {error}"))
}

fn parse_error(reason: impl Into<String>) -> FeedError {
    FeedError::Parse(reason.into())
}

#[cfg(test)]
pub(crate) mod tests;
