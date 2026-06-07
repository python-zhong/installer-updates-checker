use std::num::NonZero;

use unicode_width::UnicodeWidthStr;

use anstream::{adapter::strip_str, print};

/// Visible display width of a potentially ANSI-colored string.
/// Uses anstream's ECMA-48 compliant parser to strip control sequences
/// before measuring, allocating zero intermediate strings.
fn display_width(s: &str) -> usize {
    strip_str(s).map(|chunk| chunk.width()).sum()
}

/// A helper that displays a table.
///
/// Use `TableDisplayer::new(columns, paddings)` to create one,
/// then call `update_column_length` to help the display choose
/// a suitable width for each column. Then use `emit_row` to
/// put a row into the screen. *Don't forget* to call `emit_end`
/// after all data have been printed.
///
/// ## Notes
/// The argument `merged_columns` in function `emit_row` may be
/// confusing. It tells the table to leave sepcified columns
/// **blank** and merge it to the cell above, no matter what cell
/// data is passed to the function. *Keep in mind that* the
/// identifier of the first column is `1`. If no cell is going to
/// be merged, pass `&[]` to `merget_columns`.
///
/// ## Examples
/// ```rust
/// let data = [
///     ["Name",   "Type",       "Value",       "Comment"   ],
///     ["Tim",    "Boss",       "Working",     "Great"     ],
///     ["Jim",    "Worker",     "On Holiday",  ""          ],
///     ["Peters", "Guest",      "Exploring",   "At Company"],
///     ["Twins",  "<Multiple>", "Cooporating", "Here"      ],
///     ["Twin2",  "<Hidden>",   "<Invisible>", "There"     ],
/// ];
/// let mut displayer = TableDisplayer::new(NonZero::new(4).unwrap(), 1);
/// for row in data {
///     displayer.update_column_length(&row);
/// }
/// for (index, row) in data.iter().enumerate() {
///     if index == 5 {
///         displayer.emit_row(row, &[1, 2, 3]);
///     } else {
///         displayer.emit_row(row, &[]);
///     }
/// }
/// displayer.emit_end();
/// ```
/// Output:
/// ```text
/// +--------+------------+-------------+------------+
/// | Name   | Type       | Value       | Comment    |
/// +--------+------------+-------------+------------+
/// | Tim    | Boss       | Working     | Great      |
/// +--------+------------+-------------+------------+
/// | Jim    | Worker     | On Holiday  |            |
/// +--------+------------+-------------+------------+
/// | Peters | Guest      | Exploring   | At Company |
/// +--------+------------+-------------+------------+
/// | Twins  | <Multiple> | Cooporating | Here       |
/// |        |            |             +------------+
/// |        |            |             | There      |
/// +--------+------------+-------------+------------+
/// ```
pub struct TableDisplayer {
    columns: Vec<usize>,
    padding: usize,
    buf: String,
}

impl TableDisplayer {
    pub fn new(columns: NonZero<usize>, padding: usize) -> Self {
        Self {
            columns: vec![0; columns.get()],
            padding,
            buf: String::new(),
        }
    }

    fn emit_chars(&mut self, c: char, length: usize) {
        for _ in 1..=length {
            self.buf.push(c);
        }
    }

    fn emit_padding(&mut self) {
        self.emit_chars(' ', self.padding);
    }

    fn emit_node(&mut self) {
        self.buf.push('+');
    }

    fn emit_newline(&mut self) {
        self.buf.push('\n');
    }

    fn emit_bar(&mut self) {
        self.buf.push('|');
    }

    fn emit_seperator(&mut self, merged_columns: &[usize]) {
        for index in 0..self.columns.len() {
            let length = self.columns[index];
            // keep in mind that `merged_rows` starts at 1
            if merged_columns.contains(&(index + 1)) {
                // the column is merged
                // determine whether to emit '+' or to emit '|' on left
                // look at previous one
                if index > 0 {
                    if merged_columns.contains(&index) {
                        self.emit_bar();
                    } else {
                        self.emit_node();
                    }
                } else {
                    // first one; emits bar
                    self.emit_bar();
                }
                self.emit_chars(' ', length + self.padding * 2);
            } else {
                self.emit_node();
                self.emit_chars('-', length + self.padding * 2);
            }
        }
        if merged_columns.contains(&self.columns.len()) {
            self.emit_bar();
        } else {
            self.emit_node();
        }
        self.emit_newline();
    }

    fn emit_seperator_full(&mut self) {
        self.emit_seperator(&[]);
    }

    fn emit_line(&mut self, row: &[&str], merged_columns: &[usize]) {
        for (index, &content) in row.iter().enumerate() {
            self.emit_bar();
            if index >= self.columns.len() {
                break;
            }
            self.emit_padding();
            if merged_columns.contains(&(index + 1)) {
                self.emit_chars(' ', self.columns[index]);
            } else {
                let visible = display_width(content);
                self.buf.push_str(content);
                if visible < self.columns[index] {
                    self.emit_chars(' ', self.columns[index] - visible);
                }
            }
            self.emit_padding();
        }
        self.emit_bar();
        self.emit_newline();
    }

    pub fn update_column_length(&mut self, row: &[&str]) {
        for (index, header) in row.iter().enumerate() {
            if index >= self.columns.len() {
                break;
            }
            let old_column = self.columns[index];
            let new_column = display_width(header);
            if new_column > old_column {
                self.columns[index] = new_column;
            }
        }
    }

    pub fn emit_row(&mut self, row: &[&str], merged_columns: &[usize]) {
        self.emit_seperator(merged_columns);
        self.emit_line(row, merged_columns);
    }

    pub fn emit_end(mut self) {
        self.emit_seperator_full();
        print!("{}", self.buf);
    }
}
