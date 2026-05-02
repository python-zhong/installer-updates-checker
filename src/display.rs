use std::num::NonZero;

use unicode_width::UnicodeWidthStr;

/// ANSI escape sequence 以 `\x1b` 开头、以字母结尾。
fn skip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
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
}

impl TableDisplayer {
    pub fn new(columns: NonZero<usize>, padding: usize) -> Self {
        Self {
            columns: vec![0; columns.get()],
            padding,
        }
    }

    fn emit_chars(&self, c: char, length: usize) {
        for _ in 1..=length {
            print!("{c}");
        }
    }

    fn emit_padding(&self) {
        self.emit_chars(' ', self.padding);
    }

    fn emit_node(&self) {
        print!("+");
    }

    fn emit_newline(&self) {
        println!();
    }

    fn emit_bar(&self) {
        print!("|");
    }

    fn emit_seperator(&self, merged_columns: &[usize]) {
        for (index, &length) in self.columns.iter().enumerate() {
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

    fn emit_seperator_full(&self) {
        self.emit_seperator(&[]);
    }

    fn emit_line(&self, row: &[&str], merged_columns: &[usize]) {
        for (index, &content) in row.iter().enumerate() {
            self.emit_bar();
            if index >= self.columns.len() {
                break;
            }
            self.emit_padding();
            if merged_columns.contains(&(index + 1)) {
                self.emit_chars(' ', self.columns[index]);
            } else {
                let plain = skip_ansi(content);
                let visible = plain.width();
                print!("{content}");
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
            let new_column = skip_ansi(header).width();
            if new_column > old_column {
                self.columns[index] = new_column;
            }
        }
    }

    pub fn emit_row(&self, row: &[&str], merged_columns: &[usize]) {
        self.emit_seperator(merged_columns);
        self.emit_line(row, merged_columns);
    }

    pub fn emit_end(self) {
        self.emit_seperator_full();
    }
}

const MAX_VERB_LENGTH: usize = 9;
/// Format a verb label and message, with optional right-alignment of the verb.
pub fn format_info(verb: &str, message: &str, right_align: bool) -> String {
    if right_align {
        format!("{verb:>MAX_VERB_LENGTH$} {message}")
    } else {
        format!("{verb}: {message}")
    }
}
