use super::suite::{SuiteKind, as_only_an_ellipsis, last_child_in_body, trailing_function_or_class_def};
use crate::formatter::document::LineMode;
use crate::formatter::python::ast::{NodeId, Other, Stmt};
use crate::formatter::python::context::Formatter;
use crate::formatter::python::trivia::lines_after_ignoring_end_of_line_trivia;

const EMPTY_LINE: usize = 2;

fn class_parts<'ast>(f: &Formatter<'ast>, node: NodeId) -> Option<(&'ast [NodeId], &'ast [NodeId])> {
    let Some(Stmt::ClassDef { decorators, body, .. }) = f.ast.stmt(node) else {
        return None;
    };
    Some((decorators, body))
}

fn is_function(f: &Formatter<'_>, node: NodeId) -> bool {
    matches!(f.ast.stmt(node), Some(Stmt::FunctionDef { .. }))
}

fn is_ellipsis_only_function(f: &Formatter<'_>, node: NodeId) -> bool {
    let Some(Stmt::FunctionDef { body, .. }) = f.ast.stmt(node) else {
        return false;
    };
    as_only_an_ellipsis(f, body).is_some()
}

fn descends_to_a_class(f: &Formatter<'_>, start: Option<NodeId>) -> bool {
    let mut current = start;
    while let Some(node) = current {
        if f.comments.has_trailing_own_line(node) {
            return false;
        }
        if class_parts(f, node).is_some() {
            return true;
        }
        current = last_child_in_body(f, node);
    }
    false
}

// `stub_suite_can_omit_empty_line` de ruff: clases de sólo `...` seguidas, o una función stub
// seguida de otra función.
fn can_omit_empty_line(f: &Formatter<'_>, preceding: NodeId, following: NodeId) -> bool {
    let is_ellipsis_only_class =
        |node| class_parts(f, node).is_some_and(|(_, body)| as_only_an_ellipsis(f, body).is_some());
    let class_sequence = is_ellipsis_only_class(preceding)
        && class_parts(f, following).is_some_and(|(decorators, body)| {
            decorators.is_empty() && as_only_an_ellipsis(f, body).is_some()
        });
    let function_after_stub = is_ellipsis_only_function(f, preceding) && is_function(f, following);
    class_sequence || function_after_stub
}

// `should_insert_blank_line_after_class_in_stub_file` de ruff (`blank_line_after_nested_stub_class`).
fn requires_empty_line_after_class(f: &Formatter<'_>, preceding: NodeId, following: NodeId) -> bool {
    let Some((decorators, body)) = class_parts(f, preceding) else {
        return descends_to_a_class(f, last_child_in_body(f, preceding));
    };
    if as_only_an_ellipsis(f, body).is_none() {
        return !f.comments.has_trailing_own_line(preceding);
    }
    let following_needs_separation =
        class_parts(f, following).is_some_and(|(following_decorators, following_body)| {
            as_only_an_ellipsis(f, following_body).is_none() || !following_decorators.is_empty()
        });
    !decorators.is_empty() || following_needs_separation || is_function(f, following)
}

// `stub_file_empty_lines` de ruff: en un `.pyi` las funciones y clases van separadas por una
// línea en blanco como mucho, y las de una sola línea pueden quedar juntas.
pub fn stub_file_empty_lines(
    f: &mut Formatter<'_>,
    (preceding, following): (NodeId, NodeId),
    kind: SuiteKind,
) {
    let empty_line_condition = f.comments.has_trailing(preceding)
        || f.comments.has_leading(following)
        || !can_omit_empty_line(f, preceding, following);
    let require_empty_line = requires_empty_line_after_class(f, preceding, following);
    let keeps_empty_line = if kind == SuiteKind::TopLevel {
        empty_line_condition
    } else {
        empty_line_condition && lines_after_ignoring_end_of_line_trivia(f.source, f.ast.end(preceding)) > 1
    };
    f.line(if keeps_empty_line || require_empty_line {
        LineMode::Empty
    } else {
        LineMode::Hard
    });
}

fn starts(block: &[NodeId], first: NodeId) -> bool {
    block.first() == Some(&first)
}

fn is_last_clause_of_parent(f: &Formatter<'_>, clause: NodeId) -> bool {
    let Some(statement) = f.ast.parent(clause).and_then(|parent| f.ast.stmt(parent)) else {
        return true;
    };
    if let Stmt::If { clauses, .. } = statement {
        return clauses.last() == Some(&clause);
    }
    if let Stmt::Match { cases, .. } = statement {
        return cases.last() == Some(&clause);
    }
    if let Stmt::Try {
        handlers,
        orelse,
        finalbody,
        ..
    } = statement
    {
        return handlers.last() == Some(&clause) && orelse.is_empty() && finalbody.is_empty();
    }
    true
}

fn is_last_block_of_statement(statement: &Stmt, first: NodeId) -> bool {
    if let Stmt::If { body, clauses, .. } = statement {
        return !starts(body, first) || clauses.is_empty();
    }
    if let Stmt::For { body, orelse, .. } | Stmt::While { body, orelse, .. } = statement {
        return !starts(body, first) || orelse.is_empty();
    }
    if let Stmt::Try {
        body,
        orelse,
        finalbody,
        ..
    } = statement
    {
        if starts(body, first) {
            return false;
        }
        return !starts(orelse, first) || finalbody.is_empty();
    }
    true
}

// `SuiteKind::last_suite_in_statement` de ruff: si después de este bloque la sentencia sigue con
// otro (`elif`, `else`, `except`, `finally` u otro `case`).
fn is_last_suite_in_statement(f: &Formatter<'_>, statements: &[NodeId], kind: SuiteKind) -> bool {
    let Some(first) = statements.first().copied() else {
        return true;
    };
    let Some(parent) = f.ast.parent(first) else {
        return true;
    };
    if kind != SuiteKind::Other {
        return true;
    }
    if let Some(statement) = f.ast.stmt(parent) {
        return is_last_block_of_statement(statement, first);
    }
    if matches!(
        f.ast.other(parent),
        Some(Other::ElifElseClause { .. } | Other::ExceptHandler { .. } | Other::MatchCase { .. })
    ) {
        return is_last_clause_of_parent(f, parent);
    }
    true
}

fn last_trailing_own_line_end(f: &Formatter<'_>, last: NodeId) -> Option<usize> {
    let mut current = Some(last);
    while let Some(node) = current {
        if f.comments.has_trailing_own_line(node) {
            return f.comments.trailing(node).last().map(|comment| comment.span.end);
        }
        current = last_child_in_body(f, node);
    }
    None
}

// `between_alternative_blocks_empty_line` de ruff: en un `.pyi`, una clase al final de un bloque
// que sigue con otro (`if ...: class A: ...` y después `else:`) deja una línea en blanco.
pub fn empty_line_between_alternative_blocks(f: &mut Formatter<'_>, statements: &[NodeId], kind: SuiteKind) {
    if !f.is_stub || is_last_suite_in_statement(f, statements, kind) {
        return;
    }
    let Some(last) = statements.last().copied() else {
        return;
    };
    let Some(last_def_or_class) = trailing_function_or_class_def(f, last) else {
        return;
    };
    if class_parts(f, last_def_or_class).is_none() {
        return;
    }
    let end = last_trailing_own_line_end(f, last).unwrap_or_else(|| f.ast.end(last_def_or_class));
    if lines_after_ignoring_end_of_line_trivia(f.source, end) < EMPTY_LINE {
        f.line(LineMode::Empty);
    }
}
