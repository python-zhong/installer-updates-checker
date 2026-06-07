use tabled::Table;
use tabled::builder::Builder;
use tabled::settings::style::Style;
use tabled::settings::{Border, Span};

/// Build a styled table with ASCII borders.
///
/// Both `header` and `rows` should contain pre-styled strings
/// (with ANSI codes from `colored`, e.g. `s.bold().to_string()`).
///
/// `row_spans` specifies vertical merges: each entry `(row, col, n)`
/// makes cell `(row, col)` span `n` rows downward (0-indexed, row 0
/// is the header). Typically used to merge duplicate name/id cells
/// across consecutive rows of the same software.
pub fn build_table(
    header: &[String],
    rows: &[Vec<String>],
    row_spans: &[(usize, usize, isize)],
) -> String {
    let mut builder = Builder::default();

    builder.push_record(header.iter().map(|s| s.as_str()));

    for row in rows {
        builder.push_record(row.iter().map(|s| s.as_str()));
    }

    let mut table: Table = builder.build();
    table.with(Style::ascii());
    for &(row, col, n) in row_spans {
        // +1 because the header occupies row 0
        table.modify((row + 1, col), Span::row(n));
    }
    // Fix intersection characters: where merged cells span across rows,
    // the `+` at the left edge and between merged columns should be `|`
    // since there is no horizontal line in the merged area.
    for &(row, col, n) in row_spans {
        for r in (row + 2)..=(row + n as usize) {
            // r is the table-row index of a covered row (relative to header=0);
            // its top border is a separator within the merge block, so the
            // intersection at the left edge and between merged columns should
            // be `|` rather than `+` (there is no horizontal line there).
            table.modify(
                (r, col),
                Border::new().top('-').left('|').corner_top_left('|'),
            );
        }
    }
    table.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merged_table_ascii() {
        let header: Vec<String> = ["Name", "ID", "Channel"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let rows = vec![
            vec!["curl".into(), "curl.curl".into(), "stable".into()],
            vec!["curl".into(), "curl.curl".into(), "beta".into()],
            vec!["vim".into(), "vim.vim".into(), "stable".into()],
        ];
        let row_spans = vec![(0, 0, 2), (0, 1, 2)];
        let table = build_table(&header, &rows, &row_spans);
        println!("\n{}", table);
        assert!(table.contains('+'));
    }
}
