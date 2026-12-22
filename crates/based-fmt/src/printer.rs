//! The line-based layout engine: classify source lines as blank/comment/code,
//! walk each declaration, and emit body lines in the canonical layout while
//! reproducing full-line comments in their original slots and end-of-line comments
//! after the line they followed.

use crate::comments::comment_spans;
use crate::*;

/// Shapes wider than this (rendered on one line) break onto a line per field.
const SHAPE_INLINE_MAX: usize = 46;
const INDENT: &str = "  ";

#[derive(Clone)]
enum LineKind {
    Blank,
    Comment(String),
    Code,
    /// A comment line already printed.
    Taken,
}

pub(crate) struct Printer {
    /// Byte offset of each line's first byte.
    line_starts: Vec<usize>,
    /// Classification of each line, parallel to `line_starts`.
    lines: Vec<LineKind>,
    /// The end-of-line comment following code on each line, parallel to `lines`;
    /// taken (left `None`) once printed.
    trailing: Vec<Option<String>>,
    /// The highest output line an end-of-line comment has been placed on.
    last_commented: Option<usize>,
    out: Vec<String>,
}

impl Printer {
    pub(crate) fn new(src: &str) -> Self {
        let mut line_starts = vec![0usize];
        for (i, b) in src.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(i + 1);
            }
        }
        let mut lines = Vec::with_capacity(line_starts.len());
        for (i, &start) in line_starts.iter().enumerate() {
            let end = line_starts.get(i + 1).map_or(src.len(), |&n| n - 1);
            let text = src[start..end].trim_end();
            lines.push(if text.is_empty() {
                LineKind::Blank
            } else if text.trim_start().starts_with('#') {
                LineKind::Comment(text.trim_start().to_string())
            } else {
                LineKind::Code
            });
        }
        let mut trailing = vec![None; lines.len()];
        for (start, end) in comment_spans(src) {
            let l = match line_starts.binary_search(&start) {
                Ok(l) => l,
                Err(l) => l - 1,
            };
            if matches!(lines[l], LineKind::Code) {
                trailing[l] = Some(src[start..end].to_string());
            }
        }
        Self {
            line_starts,
            lines,
            trailing,
            last_commented: None,
            out: Vec::new(),
        }
    }

    /// Take the full-line comment on source line `i`, if it hasn't been printed yet.
    fn take_line(&mut self, i: usize) -> Option<String> {
        match &self.lines[i] {
            LineKind::Comment(_) => match std::mem::replace(&mut self.lines[i], LineKind::Taken) {
                LineKind::Comment(c) => Some(c),
                _ => None,
            },
            _ => None,
        }
    }

    /// Take the end-of-line comments on source lines `[from, to]`, in line order.
    fn take_trailing(&mut self, from: usize, to: usize) -> Vec<String> {
        let to = to.min(self.trailing.len().saturating_sub(1));
        (from..=to)
            .filter_map(|i| self.trailing.get_mut(i).and_then(Option::take))
            .collect()
    }

    /// Append the end-of-line comments on `[from, to]` to the last output line.
    fn append_trailing(&mut self, from: usize, to: usize) {
        let cs = self.take_trailing(from, to);
        if !cs.is_empty() {
            if let Some(last) = self.out.last_mut() {
                last.push(' ');
                last.push_str(&cs.join(" "));
                self.last_commented = Some(self.out.len() - 1);
            }
        }
    }

    /// Record the end-of-line comments on `[from, to]` against the last output line,
    /// for `align_trailing` to place once the body is complete.
    fn pend_trailing(&mut self, from: usize, to: usize, pending: &mut Vec<(usize, String)>) {
        let cs = self.take_trailing(from, to);
        if !cs.is_empty() {
            pending.push((self.out.len() - 1, cs.join(" ")));
        }
    }

    /// Append each pending comment to its output line, column-aligned across the body.
    fn align_trailing(&mut self, pending: Vec<(usize, String)>) {
        let col = pending
            .iter()
            .map(|(i, _)| self.out[*i].chars().count())
            .max()
            .unwrap_or(0);
        for (i, c) in pending {
            let line = &mut self.out[i];
            let pad = col - line.chars().count() + 1;
            line.push_str(&" ".repeat(pad));
            line.push_str(&c);
            self.last_commented = self.last_commented.max(Some(i));
        }
    }

    /// Reproduce the comments on `[from, to]` a declaration's printer didn't place
    /// (interior to a construct it collapses or re-lays out): a lone end-of-line comment
    /// follows the last line; otherwise each takes its own line after it, in source order.
    fn emit_leftover_comments(&mut self, from: usize, to: usize) {
        let to = to.min(self.lines.len().saturating_sub(1));
        let mut cs = Vec::new();
        let mut full_line = false;
        for i in from..=to {
            if let Some(c) = self.take_line(i) {
                cs.push(c);
                full_line = true;
            }
            cs.extend(self.take_trailing(i, i));
        }
        let last_has_comment = self.last_commented == Some(self.out.len().saturating_sub(1));
        match cs.as_slice() {
            [] => {}
            [c] if !full_line && !last_has_comment => {
                if let Some(last) = self.out.last_mut() {
                    last.push(' ');
                    last.push_str(c);
                }
            }
            _ => self.out.extend(cs),
        }
    }

    /// Line index containing byte `offset` (the last line whose start is `<= offset`).
    fn line_of(&self, offset: usize) -> usize {
        match self.line_starts.binary_search(&offset) {
            Ok(l) => l,
            Err(l) => l - 1,
        }
    }

    /// Emit the comment/blank trivia on source lines `[from, to)`. Comments print
    /// verbatim; blank runs collapse to a single blank in the final pass.
    fn emit_trivia(&mut self, from: usize, to: usize) {
        for i in from..to {
            match self.take_line(i) {
                Some(c) => self.out.push(c),
                None if matches!(self.lines[i], LineKind::Blank) => self.out.push(String::new()),
                None => {}
            }
        }
    }

    /// Emit only the comment lines on `[from, to)` (used within a model header, where
    /// blank lines between decorators are dropped).
    fn emit_header_comments(&mut self, from: usize, to: usize) {
        for i in from..to {
            if let Some(c) = self.take_line(i) {
                self.out.push(c);
            }
        }
    }

    /// Emit the comment lines on `[from, to)` re-indented to a body at `indent` levels
    /// (blank lines between body members are dropped). Used to reproduce comments that sit
    /// between — or after — the members of a model / mutation / shape body.
    fn emit_body_comments(&mut self, from: usize, to: usize, indent: usize) {
        let pad = INDENT.repeat(indent);
        for i in from..to.min(self.lines.len()) {
            if let Some(c) = self.take_line(i) {
                self.out.push(format!("{pad}{c}"));
            }
        }
    }

    pub(crate) fn file(mut self, decls: &[Decl]) -> String {
        let mut cursor = 0usize;
        for decl in decls {
            let start = decl_start(decl) as usize;
            let end = decl_span(decl).end as usize;
            self.emit_trivia(cursor, self.line_of(start));
            self.decl(decl);
            let (first, last) = (self.line_of(start), self.line_of(end.saturating_sub(1)));
            self.emit_leftover_comments(first, last);
            cursor = last + 1;
        }
        self.emit_trivia(cursor, self.lines.len());
        finish(self.out)
    }

    fn decl(&mut self, decl: &Decl) {
        match decl {
            Decl::Model(m) => self.model(m),
            Decl::Shape(s) => self.shape(s),
            Decl::Scope(s) => self.out.push(scope_decl(s)),
            Decl::Enum(e) => self.out.push(enum_decl(e)),
            Decl::Query(q) => self.query(q),
            Decl::Mutation(m) => self.mutation(m),
            Decl::Filter(f) => self.out.push(named_filter(f)),
        }
    }

    // ---------- models -----------------------------------------------------

    fn model(&mut self, m: &Model) {
        // Decorators + `@scope` refs share the header, one per line, in source order.
        let mut header: Vec<HeaderItem> = Vec::new();
        header.extend(m.decorators.iter().map(HeaderItem::Deco));
        header.extend(m.scopes.iter().map(HeaderItem::Scope));
        header.sort_by_key(HeaderItem::start);

        let mut prev_end_line: Option<usize> = None;
        for item in &header {
            let item_line = self.line_of(item.start() as usize);
            if let Some(prev) = prev_end_line {
                self.emit_header_comments(prev + 1, item_line);
            }
            self.out.push(item.render());
            let end_line = self.line_of(item.end().saturating_sub(1) as usize);
            self.append_trailing(item_line, end_line);
            prev_end_line = Some(end_line);
        }
        if let Some(prev) = prev_end_line {
            self.emit_header_comments(prev + 1, self.line_of(m.name.span.start as usize));
        }

        let name_line = self.line_of(m.name.span.start as usize);
        if m.members.is_empty() {
            self.out.push(format!("{} {{}}", m.name.node));
            return;
        }
        self.out.push(format!("{} {{", m.name.node));
        self.append_trailing(name_line, name_line);
        let name_w = m
            .members
            .iter()
            .filter_map(field_of)
            .map(|f| f.name.node.len())
            .max()
            .unwrap_or(0);
        let inverse_w = m
            .members
            .iter()
            .filter_map(field_of)
            .filter(|f| f.inverse.is_some())
            .map(|f| type_expr(&f.ty).len())
            .max()
            .unwrap_or(0);
        let close = self.line_of((m.span.end as usize).saturating_sub(1));
        let mut cursor = name_line + 1;
        let mut pending = Vec::new();
        for member in &m.members {
            let sp = member_span(member);
            let ml = self.line_of(sp.start as usize);
            self.emit_body_comments(cursor, ml.max(cursor), 1);
            let end_line = self.line_of((sp.end as usize).saturating_sub(1));
            cursor = end_line + 1;
            self.out.push(match member {
                Member::Field(f) => format!("{INDENT}{}", field(f, name_w, inverse_w)),
                Member::Index(ix) => format!("{INDENT}{}", index_decl(ix)),
                Member::SoftOverride(so) => {
                    format!("{INDENT}{}: {}", soft_op(so.op), raw_sql(&so.raw))
                }
                Member::Generated(g) => {
                    format!("{INDENT}{} = {}", g.name.node, shape_expr(&g.expr, 0))
                }
            });
            self.pend_trailing(ml, end_line.min(close.saturating_sub(1)), &mut pending);
        }
        self.align_trailing(pending);
        self.emit_body_comments(cursor, close, 1);
        self.out.push("}".to_string());
        self.append_trailing(close, close);
    }

    // ---------- shapes -----------------------------------------------------

    fn shape(&mut self, s: &Shape) {
        let inline = format!(
            "shape {} from {} {{ {} }}",
            s.name.node,
            s.from.node,
            s.body
                .iter()
                .map(shape_field_inline)
                .collect::<Vec<_>>()
                .join(", ")
        );
        if s.body.is_empty() {
            self.out
                .push(format!("shape {} from {} {{}}", s.name.node, s.from.node));
            return;
        }
        if inline.len() <= SHAPE_INLINE_MAX {
            self.out.push(inline);
            return;
        }
        self.out
            .push(format!("shape {} from {} {{", s.name.node, s.from.node));
        let rename_w = s
            .body
            .iter()
            .filter_map(|f| match f {
                ShapeField::Rename { out, .. } | ShapeField::Flatten { out, .. } => {
                    Some(out.node.len())
                }
                _ => None,
            })
            .max()
            .unwrap_or(0);
        let open = self.line_of(s.name.span.start as usize);
        self.append_trailing(open, open);
        let close = self.line_of((s.span.end as usize).saturating_sub(1));
        let mut cursor = open + 1;
        let starts: Vec<usize> = s
            .body
            .iter()
            .map(|f| shape_field_start(f).map_or(cursor, |st| self.line_of(st as usize)))
            .collect();
        let mut pending = Vec::new();
        for (i, f) in s.body.iter().enumerate() {
            let fl = starts[i];
            self.emit_body_comments(cursor, fl.max(cursor), 1);
            cursor = fl.max(cursor) + 1;
            self.out
                .push(format!("{INDENT}{}", shape_field_block(f, rename_w)));
            // A field owns its lines up to the next field's start (or the closing brace).
            let next = starts.get(i + 1).copied().unwrap_or(close);
            self.pend_trailing(
                fl,
                next.saturating_sub(1).max(fl).min(close.saturating_sub(1)),
                &mut pending,
            );
        }
        self.align_trailing(pending);
        self.emit_body_comments(cursor, close, 1);
        self.out.push("}".to_string());
        self.append_trailing(close, close);
    }

    // ---------- queries ----------------------------------------------------

    fn query(&mut self, q: &Query) {
        let prefix = format!(
            "query {}({}) -> {}{}",
            q.name.node,
            params(&q.params),
            ret_type(&q.ret),
            scope_ack(q.scoped.as_ref(), q.unscoped.as_ref()),
        );
        match &q.body {
            QueryBody::Bare => self.out.push(format!("{prefix};")),
            QueryBody::Inline(clauses) => {
                let tail: String = clauses.iter().map(|c| format!(" {}", clause(c))).collect();
                self.out.push(format!("{prefix}{tail};"));
            }
            QueryBody::Block(stmt) => {
                if stmt.clauses.len() <= 1 {
                    self.out
                        .push(format!("{prefix} {{ {} }}", statement_inline(stmt)));
                } else {
                    self.out.push(format!("{prefix} {{"));
                    self.statement_block(stmt);
                    self.out.push("}".to_string());
                }
            }
            // A whole-query raw body: the SQL text is opaque and reprints
            // byte-exactly; a multi-line block keeps its own layout.
            QueryBody::Raw(raw) => {
                let sql = raw_sql(raw);
                if sql.contains('\n') {
                    self.out.push(format!("{prefix} {{"));
                    self.out.push(format!("{INDENT}{sql};"));
                    self.out.push("}".to_string());
                } else {
                    self.out.push(format!("{prefix} {{ {sql}; }}"));
                }
            }
        }
    }

    /// The read statement inside an expanded query block (2+ clauses). Two or fewer
    /// clauses stay on one line; three or more break a clause per line.
    fn statement_block(&mut self, stmt: &Statement) {
        if stmt.clauses.len() <= 2 {
            self.out.push(format!("{INDENT}{}", statement_inline(stmt)));
            return;
        }
        self.out
            .push(format!("{INDENT}{} {}", verb_head(stmt), stmt.model.node));
        let last = stmt.clauses.len() - 1;
        for (i, c) in stmt.clauses.iter().enumerate() {
            // The trailing `for update` (if any) takes the `;`, so the last clause doesn't.
            let semi = if i == last && stmt.for_update.is_none() {
                ";"
            } else {
                ""
            };
            self.out
                .push(format!("{INDENT}{INDENT}{}{semi}", clause(c)));
        }
        if let Some(wait) = stmt.for_update {
            self.out
                .push(format!("{INDENT}{INDENT}{};", for_update_modifier(wait)));
        }
    }

    // ---------- mutations --------------------------------------------------

    fn mutation(&mut self, m: &Mutation) {
        let guard = match &m.guard {
            Some(g) => format!(" guard {}", g.node),
            None => String::new(),
        };
        self.out.push(format!(
            "mutation {}({}) -> {}{guard}{} {{",
            m.name.node,
            params(&m.params),
            ret_type(&m.ret),
            scope_ack(m.scoped.as_ref(), m.unscoped.as_ref()),
        ));
        let open = self.line_of(m.name.span.start as usize);
        let close = self.line_of((m.span.end as usize).saturating_sub(1));
        self.append_trailing(open, open);
        self.write_body(&m.body, open, close, 1);
        self.out.push("}".to_string());
        self.append_trailing(close, close);
    }

    /// Render a sequence of write statements (a mutation body or a `tx` block), reproducing
    /// the comments that sit between them and after the last one. Statement start lines come
    /// from each write's model ident (`write_start`); a non-`tx` statement prints on a single
    /// line, so its start line is also its extent.
    fn write_body(
        &mut self,
        writes: &[WriteStmt],
        open_line: usize,
        close_line: usize,
        indent: usize,
    ) {
        let pad = INDENT.repeat(indent);
        let mut cursor = open_line + 1;
        let starts: Vec<Option<usize>> = writes
            .iter()
            .map(|w| write_start(w).map(|st| self.line_of(st as usize)))
            .collect();
        let mut pending = Vec::new();
        for (i, w) in writes.iter().enumerate() {
            let wl = starts[i];
            if let Some(wl) = wl {
                self.emit_body_comments(cursor, wl.max(cursor), indent);
                cursor = wl + 1;
            }
            if let WriteStmt::Tx(inner) = w {
                self.out.push(format!("{pad}tx {{"));
                if let Some(wl) = wl {
                    self.append_trailing(wl, wl);
                }
                let inner_open = inner
                    .first()
                    .and_then(write_start)
                    .map_or(cursor, |s| self.line_of(s as usize));
                let inner_close = inner
                    .last()
                    .and_then(write_start)
                    .map_or(inner_open, |s| self.line_of(s as usize) + 1);
                self.write_body(inner, inner_open.saturating_sub(1), inner_close, indent + 1);
                self.out.push(format!("{pad}}}"));
                cursor = inner_close;
            } else {
                self.out.push(format!("{pad}{};", write_line(w)));
                // A statement prints on one line, so it owns every source line up
                // to the next statement's start (or the body's closing line).
                if let Some(wl) = wl {
                    let next = starts[i + 1..].iter().flatten().next().copied();
                    let last = next.unwrap_or(close_line).saturating_sub(1).max(wl);
                    self.pend_trailing(wl, last, &mut pending);
                }
            }
        }
        self.align_trailing(pending);
        self.emit_body_comments(cursor, close_line, indent);
    }
}

/// Join the output lines: collapse blank runs to a single blank, drop leading and
/// trailing blanks, and end on exactly one newline.
fn finish(lines: Vec<String>) -> String {
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    for line in lines {
        if line.is_empty() && out.last().is_none_or(std::string::String::is_empty) {
            continue;
        }
        out.push(line);
    }
    while out.last().is_some_and(std::string::String::is_empty) {
        out.pop();
    }
    if out.is_empty() {
        return String::new();
    }
    let mut s = out.join("\n");
    s.push('\n');
    s
}
