//! The tools that show something to the person, in the chat or beside it.

use std::path::Path;

use serde::Deserialize;
use serde_json::Value;

use crate::files;
use crate::model::{Chart, ComparisonRow, Metric, Table, View};

const MAX_ROWS: usize = 1000;

/// What a call asks to show.
#[derive(Debug)]
pub enum ViewRequest {
    Table(TableInput),
    Comparison(ComparisonInput),
    Report(ReportInput),
    File(FileInput),
}

#[derive(Debug, Deserialize)]
pub struct TableInput {
    title: String,
    #[serde(flatten)]
    table: Table,
}

#[derive(Debug, Deserialize)]
pub struct ComparisonInput {
    title: String,
    rows: Vec<ComparisonRow>,
}

#[derive(Debug, Deserialize)]
pub struct ReportInput {
    title: String,
    #[serde(default)]
    metrics: Vec<Metric>,
    chart: Option<Chart>,
    table: Option<Table>,
}

#[derive(Debug, Deserialize)]
pub struct FileInput {
    title: String,
    path: String,
}

impl ViewRequest {
    /// The view a call asks for. `None` when the tool is another one.
    pub fn read(tool: &str, arguments: &Value) -> Option<Result<Self, String>> {
        fn input<T: serde::de::DeserializeOwned>(
            arguments: &Value,
            request: impl Fn(T) -> ViewRequest,
        ) -> Option<Result<ViewRequest, String>> {
            let input = serde_json::from_value(arguments.clone());
            Some(
                input
                    .map(request)
                    .map_err(|error| format!("Invalid arguments: {error}")),
            )
        }
        match tool {
            "show_table" => input(arguments, Self::Table),
            "show_comparison" => input(arguments, Self::Comparison),
            "show_report" => input(arguments, Self::Report),
            "show_file" => input(arguments, Self::File),
            _ => None,
        }
    }

    /// The view, or a message for the assistant to correct it.
    pub fn view(self, folder: &Path) -> Result<View, String> {
        match self {
            Self::Table(TableInput { title, mut table }) => {
                check_table(&table)?;
                table.rows.iter_mut().flatten().for_each(put_sign_first);
                Ok(View::Table { title, table })
            }
            Self::Comparison(ComparisonInput { title, mut rows }) => {
                check_rows(rows.len())?;
                for row in &mut rows {
                    put_sign_first(&mut row.before);
                    put_sign_first(&mut row.after);
                }
                Ok(View::Comparison { title, rows })
            }
            Self::Report(ReportInput {
                title,
                mut metrics,
                mut chart,
                mut table,
            }) => {
                if let Some(table) = &table {
                    check_table(table)?;
                }
                if chart.as_ref().is_some_and(|chart| chart.points.is_empty()) {
                    return Err("The chart has no points".to_string());
                }
                if metrics.is_empty() && chart.is_none() && table.is_none() {
                    return Err("Send at least one of metrics, chart or table".to_string());
                }
                for metric in &mut metrics {
                    put_sign_first(&mut metric.value);
                    metric.change.iter_mut().for_each(put_sign_first);
                }
                let points = chart.iter_mut().flat_map(|chart| &mut chart.points);
                points
                    .filter_map(|point| point.text.as_mut())
                    .for_each(put_sign_first);
                let rows = table.iter_mut().flat_map(|table| &mut table.rows);
                rows.flatten().for_each(put_sign_first);
                Ok(View::Report {
                    title,
                    metrics,
                    chart,
                    table,
                })
            }
            Self::File(FileInput { title, path }) => files::relative_to(folder, &path)
                .filter(|relative| {
                    files::resolve_inside(folder, relative).is_ok_and(|path| path.is_file())
                })
                .map(|path| View::File { title, path })
                .ok_or_else(|| format!("There is no file {path} in the working folder")),
        }
    }
}

/// «$-55.704» becomes «-$55.704»: joining the symbol and a formatted number leaves the sign in
/// the middle.
fn put_sign_first(amount: &mut String) {
    let Some((symbol, number)) = amount.split_once(['-', '−']) else {
        return;
    };
    let unit = symbol.trim();
    // «US$» too.
    let sign = unit.trim_start_matches(|letter: char| letter.is_ascii_uppercase());
    let is_currency = matches!(sign, "$" | "€" | "£") || matches!(unit, "S/" | "S/.");
    if is_currency && number.starts_with(|digit: char| digit.is_ascii_digit()) {
        *amount = format!("-{symbol}{number}");
    }
}

fn check_table(table: &Table) -> Result<(), String> {
    check_rows(table.rows.len())?;
    let columns = table.columns.len();
    match table.rows.iter().position(|row| row.len() != columns) {
        Some(row) => Err(format!(
            "Row {row} must have {columns} values, one per column"
        )),
        None => Ok(()),
    }
}

fn check_rows(rows: usize) -> Result<(), String> {
    match rows {
        0 => Err("There are no rows to show".to_string()),
        1..=MAX_ROWS => Ok(()),
        _ => Err(format!(
            "Show at most {MAX_ROWS} rows; write the rest to a file"
        )),
    }
}
