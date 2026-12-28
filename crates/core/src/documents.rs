//! What is inside the documents of Office, for the interface to show it.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::io::Cursor;
use std::path::Path;

use calamine::{Data, Reader as _, open_workbook_auto_from_rs};

use rust_xlsxwriter::{Format, Workbook};

use crate::agents::process;
use crate::error::{AppError, ErrorCode, Result};
use crate::files;
use crate::model::{Cell, NewSheet, Sheet};

/// More than what anyone reads here: the rest is for Excel.
const MAX_ROWS: usize = 5000;
const MAX_COLUMNS: usize = 100;
/// From here on, the dots help to read a number. A year is under it.
const GROUPED_FROM: f64 = 10_000.0;
const MAX_SHEET_NAME: usize = 31;
/// It comes with the Mac, and reads Word, RTF and OpenDocument.
const TEXT_TOOL: &str = "/usr/bin/textutil";

/// The sheets of a workbook that have something.
pub async fn sheets(book: &Path) -> Result<Vec<Sheet>> {
    let bytes = files::read_whole(book)?;
    // Apart from the rest: it takes a while, and a broken file could make it fail badly.
    tokio::task::spawn_blocking(move || read_sheets(bytes))
        .await
        .map_err(AppError::internal)?
}

fn read_sheets(bytes: Vec<u8>) -> Result<Vec<Sheet>> {
    let unreadable = |error: calamine::Error| AppError::new(ErrorCode::NotFound, error.to_string());
    let mut book = open_workbook_auto_from_rs(Cursor::new(bytes)).map_err(unreadable)?;
    let mut sheets = Vec::new();
    for name in book.sheet_names() {
        // One with only a chart can't be read, and the others can.
        let Ok(cells) = book.worksheet_range(&name) else {
            continue;
        };
        let row_count = cells.height();
        let rows: Vec<Vec<String>> = cells
            .rows()
            .take(MAX_ROWS)
            .map(|row| row.iter().take(MAX_COLUMNS).map(cell_text).collect())
            .collect();
        if !rows.is_empty() {
            sheets.push(Sheet {
                name,
                rows,
                row_count,
            });
        }
    }
    Ok(sheets)
}

/// A cell as it is read in Spanish. How it is painted in Excel isn't here: a price is a number.
fn cell_text(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(text) => text.clone(),
        Data::Int(number) => number_text(*number as f64),
        Data::Float(number) => number_text(*number),
        Data::Bool(true) => "Sí".to_string(),
        Data::Bool(false) => "No".to_string(),
        Data::DateTime(moment) if moment.is_datetime() => {
            let (year, month, day, hour, minute, ..) = moment.to_ymd_hms_milli();
            let date = format!("{day:02}-{month:02}-{year}");
            match (hour, minute) {
                (0, 0) => date,
                _ => format!("{date} {hour:02}:{minute:02}"),
            }
        }
        other => other.to_string(),
    }
}

fn number_text(number: f64) -> String {
    // What a sum of decimals leaves at the end isn't part of it.
    let rounded = (number * 1e6).round() / 1e6;
    let text = rounded.to_string();
    let (whole, decimals) = text.split_once('.').unwrap_or((&text, ""));
    let mut whole = whole.to_string();
    if rounded.abs() >= GROUPED_FROM {
        let mut position = whole.len();
        let start = usize::from(whole.starts_with('-'));
        while position > start + 3 {
            position -= 3;
            whole.insert(position, '.');
        }
    }
    match decimals {
        "" => whole,
        decimals => format!("{whole},{decimals}"),
    }
}

/// Writes a workbook of Excel.
pub fn workbook(sheets: &[NewSheet]) -> Result<Vec<u8>> {
    let mut book = Workbook::new();
    let head = Format::new().set_bold();
    let mut names = HashSet::new();
    for sheet in sheets {
        let page = book.add_worksheet();
        page.set_name(sheet_name(&sheet.name, &mut names))
            .map_err(AppError::internal)?;
        for (row, cells) in (0..).zip(&sheet.rows) {
            for (column, cell) in (0..).zip(cells) {
                let is_head = sheet.has_head && row == 0;
                let written = match cell {
                    Cell::Text { text } if is_head => {
                        page.write_string_with_format(row, column, text, &head)
                    }
                    Cell::Text { text } => page.write_string(row, column, text),
                    Cell::Number { value, format } => {
                        let format = Format::new().set_num_format(format);
                        page.write_number_with_format(row, column, *value, &format)
                    }
                };
                written.map_err(AppError::internal)?;
            }
        }
        if sheet.has_head {
            page.set_freeze_panes(1, 0).map_err(AppError::internal)?;
        }
        page.autofit();
    }
    book.save_to_buffer().map_err(AppError::internal)
}

/// Excel only takes short names, without some marks, and each one once.
fn sheet_name(name: &str, used: &mut HashSet<String>) -> String {
    let name: String = name
        .chars()
        .filter(|character| !"[]:*?/\\'".contains(*character))
        .take(MAX_SHEET_NAME - 3)
        .collect();
    let name = name.trim();
    let name = if name.is_empty() { "Datos" } else { name };
    let mut numbered = name.to_string();
    let mut n = 1;
    while !used.insert(numbered.to_lowercase()) {
        n += 1;
        numbered = format!("{name} {n}");
    }
    numbered
}

/// A text document as a page.
pub async fn page(document: &Path) -> Result<String> {
    let mut command = process::clean_command(TEXT_TOOL, OsStr::new("/usr/bin:/bin"));
    // Without what it names on the internet.
    command
        .args(["-convert", "html", "-noload", "-stdout"])
        .arg(document);
    let output = command.kill_on_drop(true).output().await?;
    if !output.status.success() || output.stdout.is_empty() {
        return Err(AppError::new(ErrorCode::NotFound, "not a text document"));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
