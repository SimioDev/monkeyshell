#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionKind {
    Staged,
    Unstaged,
    UntrackedFile,
    UntrackedDirectory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Added,
    Removed,
    Context,
    Hunk,
    Note,
    Section(SectionKind),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffRow {
    pub kind: RowKind,
    pub old: Option<u32>,
    pub new: Option<u32>,
    pub text: String,
    pub emphasis: Option<(usize, usize)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DiffStats {
    pub added: u32,
    pub removed: u32,
}

fn section_of(line: &str) -> Option<SectionKind> {
    match line {
        "== Staged changes ==" => Some(SectionKind::Staged),
        "== Unstaged changes ==" => Some(SectionKind::Unstaged),
        "== Untracked file ==" => Some(SectionKind::UntrackedFile),
        "== Untracked directory ==" => Some(SectionKind::UntrackedDirectory),
        _ => None,
    }
}

pub fn parse_hunk_header(line: &str) -> Option<(u32, u32)> {
    let rest = line.strip_prefix("@@ -")?;
    let (old_part, rest) = rest.split_once(' ')?;
    let new_part = rest.strip_prefix('+')?.split(' ').next()?;
    let start = |part: &str| part.split(',').next()?.parse::<u32>().ok();
    Some((start(old_part)?, start(new_part)?))
}

fn is_header_noise(line: &str) -> bool {
    line.starts_with("diff ")
        || line.starts_with("index ")
        || line.starts_with("--- ")
        || line.starts_with("+++ ")
        || line.starts_with("new file")
        || line.starts_with("deleted file")
        || line.starts_with("old mode")
        || line.starts_with("new mode")
        || line.starts_with("similarity ")
        || line.starts_with("rename ")
        || line.starts_with("copy ")
        || line.starts_with("\\ ")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Header,
    Hunk,
    UntrackedFile,
}

pub fn build_rows(lines: &[String]) -> Vec<DiffRow> {
    let mut rows: Vec<DiffRow> = Vec::with_capacity(lines.len());
    let mut mode = Mode::Header;
    let (mut old, mut new) = (0u32, 0u32);
    for line in lines {
        if let Some(kind) = section_of(line) {
            mode = if kind == SectionKind::UntrackedFile {
                new = 1;
                Mode::UntrackedFile
            } else {
                Mode::Header
            };
            rows.push(DiffRow {
                kind: RowKind::Section(kind),
                old: None,
                new: None,
                text: line.clone(),
                emphasis: None,
            });
            continue;
        }
        if mode == Mode::UntrackedFile {
            rows.push(DiffRow {
                kind: RowKind::Added,
                old: None,
                new: Some(new),
                text: line.clone(),
                emphasis: None,
            });
            new = new.saturating_add(1);
            continue;
        }
        if line.starts_with("diff ") {
            mode = Mode::Header;
            continue;
        }
        if let Some((o, n)) = parse_hunk_header(line) {
            mode = Mode::Hunk;
            old = o;
            new = n;
            rows.push(DiffRow {
                kind: RowKind::Hunk,
                old: None,
                new: None,
                text: line.clone(),
                emphasis: None,
            });
            continue;
        }
        if mode == Mode::Hunk {
            if line.starts_with("\\ ") {
                continue;
            }
            let (kind, text) = match line.chars().next() {
                Some('+') => (RowKind::Added, &line[1..]),
                Some('-') => (RowKind::Removed, &line[1..]),
                Some(' ') => (RowKind::Context, &line[1..]),
                _ => (RowKind::Context, line.as_str()),
            };
            let row = match kind {
                RowKind::Added => {
                    let row = DiffRow {
                        kind,
                        old: None,
                        new: Some(new),
                        text: text.to_string(),
                        emphasis: None,
                    };
                    new = new.saturating_add(1);
                    row
                }
                RowKind::Removed => {
                    let row = DiffRow {
                        kind,
                        old: Some(old),
                        new: None,
                        text: text.to_string(),
                        emphasis: None,
                    };
                    old = old.saturating_add(1);
                    row
                }
                _ => {
                    let row = DiffRow {
                        kind,
                        old: Some(old),
                        new: Some(new),
                        text: text.to_string(),
                        emphasis: None,
                    };
                    old = old.saturating_add(1);
                    new = new.saturating_add(1);
                    row
                }
            };
            rows.push(row);
            continue;
        }
        if is_header_noise(line) || line.trim().is_empty() {
            continue;
        }
        rows.push(DiffRow {
            kind: RowKind::Note,
            old: None,
            new: None,
            text: line.clone(),
            emphasis: None,
        });
    }
    mark_word_changes(&mut rows);
    rows
}

pub fn changed_span(old: &str, new: &str) -> Option<((usize, usize), (usize, usize))> {
    let a: Vec<char> = old.chars().collect();
    let b: Vec<char> = new.chars().collect();
    if a == b || a.is_empty() || b.is_empty() {
        return None;
    }
    let prefix = a.iter().zip(b.iter()).take_while(|(x, y)| x == y).count();
    let max_suffix = a.len().min(b.len()) - prefix;
    let suffix = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take(max_suffix)
        .take_while(|(x, y)| x == y)
        .count();
    let common = prefix + suffix;
    if common * 2 < a.len().min(b.len()) {
        return None;
    }
    Some(((prefix, a.len() - suffix), (prefix, b.len() - suffix)))
}

fn mark_word_changes(rows: &mut [DiffRow]) {
    let mut i = 0;
    while i < rows.len() {
        if rows[i].kind != RowKind::Removed {
            i += 1;
            continue;
        }
        let removed_start = i;
        while i < rows.len() && rows[i].kind == RowKind::Removed {
            i += 1;
        }
        let added_start = i;
        while i < rows.len() && rows[i].kind == RowKind::Added {
            i += 1;
        }
        let removed = added_start - removed_start;
        let added = i - added_start;
        if removed != added {
            continue;
        }
        for k in 0..removed {
            let spans = changed_span(&rows[removed_start + k].text, &rows[added_start + k].text);
            if let Some((old_span, new_span)) = spans {
                rows[removed_start + k].emphasis = Some(old_span);
                rows[added_start + k].emphasis = Some(new_span);
            }
        }
    }
}

pub fn stats(rows: &[DiffRow]) -> DiffStats {
    let mut out = DiffStats::default();
    for row in rows {
        match row.kind {
            RowKind::Added => out.added += 1,
            RowKind::Removed => out.removed += 1,
            _ => {}
        }
    }
    out
}

pub fn gutter_digits(rows: &[DiffRow]) -> usize {
    let max = rows
        .iter()
        .flat_map(|row| [row.old, row.new])
        .flatten()
        .max()
        .unwrap_or(0);
    max.to_string().len().max(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    const SAMPLE: &str = "diff --git a/a.rs b/a.rs
index 111..222 100644
--- a/a.rs
+++ b/a.rs
@@ -10,4 +10,5 @@ fn main() {
 keep
-let x = 1;
+let x = 2;
+let y = 3;
 tail
@@ -40,2 +41,2 @@
 a
-b
+c";

    #[test]
    fn hunk_headers_give_the_starting_line_of_each_side() {
        assert_eq!(parse_hunk_header("@@ -10,4 +12,5 @@ fn x()"), Some((10, 12)));
        assert_eq!(parse_hunk_header("@@ -1 +1 @@"), Some((1, 1)));
        assert_eq!(parse_hunk_header("@@ -0,0 +1,3 @@"), Some((0, 1)));
        assert_eq!(parse_hunk_header("@@ broken"), None);
        assert_eq!(parse_hunk_header("@@ -x +y @@"), None);
        assert_eq!(parse_hunk_header(""), None);
    }

    #[test]
    fn rows_carry_line_numbers_on_the_right_sides() {
        let rows = build_rows(&lines(SAMPLE));
        let kinds: Vec<_> = rows.iter().map(|r| r.kind).collect();
        assert_eq!(
            kinds,
            vec![
                RowKind::Hunk,
                RowKind::Context,
                RowKind::Removed,
                RowKind::Added,
                RowKind::Added,
                RowKind::Context,
                RowKind::Hunk,
                RowKind::Context,
                RowKind::Removed,
                RowKind::Added,
            ]
        );
        assert_eq!((rows[1].old, rows[1].new), (Some(10), Some(10)));
        assert_eq!((rows[2].old, rows[2].new), (Some(11), None));
        assert_eq!((rows[3].old, rows[3].new), (None, Some(11)));
        assert_eq!((rows[4].old, rows[4].new), (None, Some(12)));
        assert_eq!((rows[5].old, rows[5].new), (Some(12), Some(13)));
        assert_eq!((rows[7].old, rows[7].new), (Some(40), Some(41)));
        assert_eq!((rows[8].old, rows[8].new), (Some(41), None));
        assert_eq!((rows[9].old, rows[9].new), (None, Some(42)));
        assert_eq!(rows[2].text, "let x = 1;");
    }

    #[test]
    fn file_headers_are_hidden_but_notes_and_sections_survive() {
        let rows = build_rows(&lines(
            "== Staged changes ==\ndiff --git a/x b/x\nnew file mode 100644\nindex 0..1\n--- /dev/null\n+++ b/x\n@@ -0,0 +1 @@\n+hi\ndiff --git a/y b/y\nBinary files a/y and b/y differ",
        ));
        assert_eq!(rows[0].kind, RowKind::Section(SectionKind::Staged));
        assert_eq!(rows[1].kind, RowKind::Hunk);
        assert_eq!(rows[2].kind, RowKind::Added);
        assert_eq!(rows[3].kind, RowKind::Note);
    }

    #[test]
    fn untracked_previews_are_numbered_from_one_as_additions() {
        let rows = build_rows(&lines("== Untracked file ==\nfresh\nsecond"));
        assert_eq!(rows[0].kind, RowKind::Section(SectionKind::UntrackedFile));
        assert_eq!((rows[1].kind, rows[1].new), (RowKind::Added, Some(1)));
        assert_eq!((rows[2].kind, rows[2].new), (RowKind::Added, Some(2)));
        assert_eq!(stats(&rows), DiffStats { added: 2, removed: 0 });
    }

    #[test]
    fn plain_messages_become_notes() {
        let rows = build_rows(&lines("No textual changes to show."));
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].kind, RowKind::Note);
        let rows = build_rows(&lines("== Untracked directory ==\nsrc/\nREADME.md"));
        assert_eq!(rows[1].kind, RowKind::Note);
    }

    #[test]
    fn the_no_newline_marker_and_blank_lines_are_dropped() {
        let rows = build_rows(&lines("@@ -1 +1 @@\n-a\n\\ No newline at end of file\n+b"));
        assert_eq!(rows.len(), 3);
    }

    #[test]
    fn stats_count_additions_and_removals() {
        let rows = build_rows(&lines(SAMPLE));
        assert_eq!(stats(&rows), DiffStats { added: 3, removed: 2 });
    }

    #[test]
    fn paired_lines_get_the_changed_middle_marked() {
        let rows = build_rows(&lines("@@ -1 +1 @@\n-let x = 1;\n+let x = 2;"));
        assert_eq!(rows[1].emphasis, Some((8, 9)));
        assert_eq!(rows[2].emphasis, Some((8, 9)));
    }

    #[test]
    fn unpaired_or_unrelated_lines_are_not_emphasised() {
        let rows = build_rows(&lines("@@ -1,2 +1 @@\n-aaa\n-bbb\n+zzz"));
        assert!(rows.iter().all(|r| r.emphasis.is_none()));
        let rows = build_rows(&lines("@@ -1 +1 @@\n-abcdefgh\n+12345678"));
        assert!(rows.iter().all(|r| r.emphasis.is_none()));
    }

    #[test]
    fn changed_span_handles_unicode_and_identical_text() {
        assert_eq!(changed_span("same", "same"), None);
        assert_eq!(changed_span("", "x"), None);
        assert_eq!(changed_span("caf\u{e9} one", "caf\u{e9} two"), Some(((5, 8), (5, 8))));
    }

    #[test]
    fn broken_input_never_panics() {
        let weird = vec![
            "@@ -999999999999 +1 @@".to_string(),
            "+\u{1f600}".to_string(),
            "-".to_string(),
            "".to_string(),
            "@@ -4294967295 +4294967295 @@".to_string(),
            " a".to_string(),
            " b".to_string(),
        ];
        let rows = build_rows(&weird);
        assert!(!rows.is_empty());
    }

    #[test]
    fn gutters_are_at_least_two_digits_wide() {
        assert_eq!(gutter_digits(&[]), 2);
        let rows = build_rows(&lines("@@ -999 +1000 @@\n a"));
        assert_eq!(gutter_digits(&rows), 4);
    }
}
