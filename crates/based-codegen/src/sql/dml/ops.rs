//! Map a DSL comparison and arithmetic operator to SQL.

use super::*;

/// `lhs op rhs` for one comparison. `in` takes a value list; `has` is JSON-array containment
/// (Postgres `arr @> value`, MySQL-family `value MEMBER OF(arr)`); `~ all` / `~ any` match a
/// pattern list.
pub(crate) fn compare_sql(dialect: Dialect, lhs: &str, op: Op, rhs: &str) -> String {
    let sym = match op {
        Op::Eq => "=",
        Op::Ne => "<>",
        Op::Gt => ">",
        Op::Lt => "<",
        Op::Ge => ">=",
        Op::Le => "<=",
        Op::Like => "LIKE",
        Op::LikeAll => return like_list(dialect, lhs, Quantifier::All, rhs),
        Op::LikeAny => return like_list(dialect, lhs, Quantifier::Any, rhs),
        Op::In => return in_list(lhs, rhs),
        Op::Has => {
            return match dialect {
                Dialect::Postgres => format!("{lhs} @> {rhs}"),
                _ => format!("{rhs} MEMBER OF({lhs})"),
            }
        }
    };
    format!("{lhs} {sym} {rhs}")
}

/// `lhs IN (…)` against a runtime-sized list placeholder, written as a `{:p IN lhs}` the
/// runtime expands — to `lhs IN (?, …)`, or a constant false for an empty list so `not (…)`
/// is its exact complement (`IN (NULL)` would be NULL under negation too).
fn in_list(lhs: &str, rhs: &str) -> String {
    if rhs.starts_with(':') {
        format!("{{{rhs} IN {lhs}}}")
    } else {
        format!("{lhs} IN ({rhs})")
    }
}

pub(crate) fn arith_op_sql(op: ArithOp) -> &'static str {
    match op {
        ArithOp::Add => "+",
        ArithOp::Sub => "-",
        ArithOp::Mul => "*",
        ArithOp::Div => "/",
    }
}
