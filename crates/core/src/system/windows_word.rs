//! A document of Word (`.docx`) as a page: its text, titles, lists and tables. It is for looking at
//! it here. The person opens it with their own program to see it as it is.

use std::fmt::Write as _;
use std::io::{Cursor, Read as _};

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use zip::ZipArchive;

use crate::error::{AppError, ErrorCode, Result};

/// Inside a small file there can be one of any size.
const MAX_TEXT_BYTES: u64 = 40 * 1024 * 1024;
/// The start of the names that Word gives to the styles of titles, in the languages of its users.
const TITLES: [&str; 6] = [
    "heading",
    "ttulo",
    "titulo",
    "título",
    "titre",
    "berschrift",
];

pub fn page(document: Vec<u8>) -> Result<String> {
    let unreadable = |error: String| AppError::new(ErrorCode::NotFound, error);
    let mut archive =
        ZipArchive::new(Cursor::new(document)).map_err(|error| unreadable(error.to_string()))?;
    let text = archive
        .by_name("word/document.xml")
        .map_err(|error| unreadable(error.to_string()))?;
    let mut xml = String::new();
    text.take(MAX_TEXT_BYTES).read_to_string(&mut xml)?;
    let body = body(&xml).map_err(|error| unreadable(error.to_string()))?;
    Ok(format!(
        "<!doctype html><meta charset=\"utf-8\"><style>body{{font-family:Calibri,\"Segoe UI\",\
         sans-serif;line-height:1.4}}table{{border-collapse:collapse}}td{{border:1px solid \
         #bbb;padding:4px 8px;vertical-align:top}}</style>{body}"
    ))
}

/// What a paragraph has, until it ends.
#[derive(Default)]
struct Paragraph {
    html: String,
    title: Option<u8>,
    is_item: bool,
}

/// How a piece of text looks.
#[derive(Default, Clone, Copy)]
struct Look {
    bold: bool,
    italic: bool,
    underlined: bool,
}

fn body(xml: &str) -> std::result::Result<String, quick_xml::Error> {
    let mut reader = Reader::from_str(xml);
    let mut page = String::new();
    let mut paragraph = Paragraph::default();
    let mut look = Look::default();
    let mut is_text = false;
    loop {
        match reader.read_event()? {
            Event::Start(tag) => match tag.local_name().as_ref() {
                "tbl" => page.push_str("<table>"),
                "tr" => page.push_str("<tr>"),
                "tc" => page.push_str("<td>"),
                "p" => paragraph = Paragraph::default(),
                "r" => look = Look::default(),
                "t" => is_text = true,
                _ => mark(&tag, &mut paragraph, &mut look),
            },
            Event::Empty(tag) => match tag.local_name().as_ref() {
                "p" => page.push_str("<p></p>"),
                "tab" => paragraph.html.push_str("&emsp;"),
                "br" | "cr" => paragraph.html.push_str("<br>"),
                _ => mark(&tag, &mut paragraph, &mut look),
            },
            Event::Text(text) if is_text => write_text(&mut paragraph.html, &text, look),
            Event::GeneralRef(name) if is_text => {
                let character = match name.resolve_char_ref()? {
                    Some(character) => character,
                    None => match name.as_ref() {
                        "amp" => '&',
                        "lt" => '<',
                        "gt" => '>',
                        "quot" => '"',
                        "apos" => '\'',
                        _ => continue,
                    },
                };
                write_text(&mut paragraph.html, &character.to_string(), look);
            }
            Event::End(tag) => match tag.local_name().as_ref() {
                "tbl" => page.push_str("</table>"),
                "tr" => page.push_str("</tr>"),
                "tc" => page.push_str("</td>"),
                "t" => is_text = false,
                "p" => {
                    let Paragraph {
                        html,
                        title,
                        is_item,
                    } = std::mem::take(&mut paragraph);
                    let _ = match title {
                        Some(level) => write!(page, "<h{level}>{html}</h{level}>"),
                        None if is_item => write!(page, "<p>•&ensp;{html}</p>"),
                        None => write!(page, "<p>{html}</p>"),
                    };
                }
                _ => {}
            },
            Event::Eof => return Ok(page),
            _ => {}
        }
    }
}

/// What a mark says of the paragraph or of the text where it is.
fn mark(tag: &BytesStart<'_>, paragraph: &mut Paragraph, look: &mut Look) {
    let value = tag
        .attributes()
        .flatten()
        .find(|attribute| attribute.key.local_name().as_ref() == "val")
        .map(|attribute| attribute.value.into_owned());
    let is_on = !matches!(value.as_deref(), Some("0" | "false" | "none"));
    match tag.local_name().as_ref() {
        "b" => look.bold = is_on,
        "i" => look.italic = is_on,
        "u" => look.underlined = is_on,
        "numPr" => paragraph.is_item = true,
        "pStyle" => {
            let style = value.unwrap_or_default().to_lowercase();
            // «ListBullet», «Listaconvietas».
            paragraph.is_item |= style.starts_with("list");
            paragraph.title = title_level(&style);
        }
        _ => {}
    }
}

/// `style` in lowercase.
fn title_level(style: &str) -> Option<u8> {
    if style == "title" {
        return Some(1);
    }
    if !TITLES.iter().any(|title| style.contains(title)) {
        return None;
    }
    let level = style.chars().last()?.to_digit(10).unwrap_or(1);
    Some(level.clamp(1, 6) as u8)
}

fn write_text(html: &mut String, text: &str, look: Look) {
    let marks = [(look.bold, "b"), (look.italic, "i"), (look.underlined, "u")];
    for (_, mark) in marks.iter().filter(|(is_on, _)| *is_on) {
        let _ = write!(html, "<{mark}>");
    }
    for character in text.chars() {
        match character {
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            other => html.push(other),
        }
    }
    for (_, mark) in marks.iter().rev().filter(|(is_on, _)| *is_on) {
        let _ = write!(html, "</{mark}>");
    }
}
