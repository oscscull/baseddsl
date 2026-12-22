//! Locate every `#` comment in a source. Comments are lexer-skipped, so they live in
//! the gaps between tokens; scanning only those gaps keeps a `#` inside a string or
//! raw-SQL literal from reading as a comment.

/// Byte ranges `[start, end)` of each comment in `src`, in source order. The range
/// excludes the line terminator and trailing whitespace.
pub(crate) fn comment_spans(src: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut gap_start = 0usize;
    for t in based_parser::lex(src).tokens {
        scan_gap(src, gap_start, t.start as usize, &mut spans);
        gap_start = t.end as usize;
    }
    scan_gap(src, gap_start, src.len(), &mut spans);
    spans
}

/// The comment texts of `src`, in source order.
pub(crate) fn comment_texts(src: &str) -> Vec<&str> {
    comment_spans(src)
        .into_iter()
        .map(|(s, e)| &src[s..e])
        .collect()
}

fn scan_gap(src: &str, from: usize, to: usize, spans: &mut Vec<(usize, usize)>) {
    let mut i = from;
    while let Some(off) = src[i..to].find('#') {
        let start = i + off;
        let line_end = src[start..to].find('\n').map_or(to, |n| start + n);
        let end = start + src[start..line_end].trim_end().len();
        spans.push((start, end));
        i = line_end;
    }
}
