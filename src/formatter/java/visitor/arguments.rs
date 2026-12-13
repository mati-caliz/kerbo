use std::collections::HashMap;

use tree_sitter::Node;

use super::{PLUS_FOUR, Visited, Visitor, ZERO, named_children};
use crate::formatter::java::doc::{BreakOp, FillMode, Indent};
use crate::formatter::java::newlines::utf16_len;

const MAX_ITEM_LENGTH_FOR_FILLING: usize = 10;
const TABULAR_PAIR: usize = 2;

// El `Tree.Kind` de javac de una expresión, para comparar columnas de argumentos.
pub fn javac_kind(source: &str, node: Node<'_>) -> String {
    let text = source.get(node.byte_range()).unwrap_or_default();
    let last = text
        .chars()
        .last()
        .map(|character| character.to_ascii_lowercase());
    let kind = match node.kind() {
        "decimal_integer_literal"
        | "hex_integer_literal"
        | "octal_integer_literal"
        | "binary_integer_literal" => {
            if last == Some('l') {
                "LONG_LITERAL"
            } else {
                "INT_LITERAL"
            }
        }
        "decimal_floating_point_literal" | "hex_floating_point_literal" => {
            if last == Some('f') {
                "FLOAT_LITERAL"
            } else {
                "DOUBLE_LITERAL"
            }
        }
        "string_literal" => "STRING_LITERAL",
        "character_literal" => "CHAR_LITERAL",
        "true" | "false" => "BOOLEAN_LITERAL",
        "null_literal" => "NULL_LITERAL",
        "method_invocation" => "METHOD_INVOCATION",
        "field_access" | "class_literal" | "scoped_identifier" => "MEMBER_SELECT",
        "identifier" | "this" | "super" => "IDENTIFIER",
        "object_creation_expression" => "NEW_CLASS",
        "array_creation_expression" | "array_initializer" => "NEW_ARRAY",
        "parenthesized_expression" => "PARENTHESIZED",
        "lambda_expression" => "LAMBDA_EXPRESSION",
        "cast_expression" => "TYPE_CAST",
        "ternary_expression" => "CONDITIONAL_EXPRESSION",
        "array_access" => "ARRAY_ACCESS",
        "method_reference" => "MEMBER_REFERENCE",
        "instanceof_expression" => "INSTANCE_OF",
        "switch_expression" => "SWITCH_EXPRESSION",
        "binary_expression" | "assignment_expression" | "unary_expression" | "update_expression" => {
            let operator = node
                .child_by_field_name("operator")
                .and_then(|operator| source.get(operator.byte_range()))
                .unwrap_or_default();
            return format!("{}:{operator}", node.kind());
        }
        other => other,
    };
    kind.to_owned()
}

fn is_new_array(node: Node<'_>) -> bool {
    matches!(node.kind(), "array_creation_expression" | "array_initializer")
}

fn array_initializers(node: Node<'_>) -> Option<Vec<Node<'_>>> {
    match node.kind() {
        "array_initializer" => Some(named_children(node)),
        "array_creation_expression" => node.child_by_field_name("value").map(named_children),
        _ => None,
    }
}

fn row_length(row: &[Node<'_>]) -> usize {
    row.iter()
        .map(|item| {
            if !is_new_array(*item) {
                return 1;
            }
            array_initializers(*item).map_or(1, |initializers| row_length(&initializers))
        })
        .sum()
}

// `actualColumn`: la columna donde empieza la expresión, o el comentario que la precede en la
// misma línea.
pub fn actual_column<'tree>(v: &Visitor<'tree>, node: Node<'tree>) -> Option<usize> {
    let input = v.builder.input;
    let token = input.token_at(node.start_byte())?;
    let start_tok = input.token_tok(token);
    let line = input.line_number(start_tok.position);
    let mut start = start_tok.position;
    for tok_index in input.toks_before(token) {
        let tok = input.tok(*tok_index);
        if input.line_number(tok.position) != line {
            break;
        }
        if tok.is_comment() {
            start = start.min(tok.position);
        }
    }
    input.column_at(start)
}

// `actualSize`: el largo de la expresión con los comentarios pegados.
pub fn actual_size<'tree>(v: &Visitor<'tree>, node: Node<'tree>) -> usize {
    let input = v.builder.input;
    let (Some(first), Some(last)) = (
        input.token_at(node.start_byte()),
        input.token_at(node.end_byte().saturating_sub(1)),
    ) else {
        return 0;
    };
    let mut start = input.token_tok(first).position;
    for tok_index in input.toks_before(first) {
        let tok = input.tok(*tok_index);
        if tok.is_comment() {
            start = start.min(tok.position);
        }
    }
    let mut end = input.token_tok(last).end();
    for tok_index in input.toks_after(last) {
        let tok = input.tok(*tok_index);
        if tok.is_comment() {
            end = end.max(tok.end());
        }
    }
    utf16_len(v.source.get(start..end).unwrap_or_default())
}

pub fn has_only_short_items<'tree>(v: &Visitor<'tree>, items: &[Node<'tree>]) -> bool {
    items
        .iter()
        .all(|item| actual_size(v, *item) < MAX_ITEM_LENGTH_FOR_FILLING)
}

pub fn parallel_kind<'tree>(v: &Visitor<'tree>, node: Node<'tree>) -> String {
    if node.kind() == "unary_expression"
        && let Some(operand) = node.child_by_field_name("operand")
    {
        return javac_kind(v.source, operand);
    }
    javac_kind(v.source, node)
}

pub fn expressions_are_parallel<'tree>(
    v: &Visitor<'tree>,
    rows: &[Vec<Node<'tree>>],
    column: usize,
    at_least: usize,
) -> bool {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for row in rows {
        if let Some(item) = row.get(column) {
            let count = counts.entry(parallel_kind(v, *item)).or_default();
            *count = count.saturating_add(1);
        }
    }
    counts.values().any(|count| *count >= at_least)
}

// `argumentsAreTabular`: cuántas columnas tienen los argumentos si en el fuente están
// escritos como una tabla, o `None`.
pub fn arguments_are_tabular<'tree>(v: &Visitor<'tree>, arguments: &[Node<'tree>]) -> Option<usize> {
    let (first, rest) = arguments.split_first()?;
    let start0 = actual_column(v, *first);
    let mut remaining = rest.iter().copied().peekable();
    let mut first_row = vec![*first];
    while let Some(next) = remaining.peek() {
        if actual_column(v, *next) <= start0 {
            break;
        }
        first_row.push(*next);
        remaining.next();
    }
    if remaining.peek().is_none() || row_length(&first_row) <= 1 {
        return None;
    }
    let mut rows = vec![first_row];
    while let Some(next) = remaining.next() {
        if actual_column(v, next) != start0 {
            return None;
        }
        let mut row = vec![next];
        while let Some(following) = remaining.peek() {
            if actual_column(v, *following) <= start0 {
                break;
            }
            row.push(*following);
            remaining.next();
        }
        rows.push(row);
    }
    let size0 = rows.first().map_or(0, Vec::len);
    if !expressions_are_parallel(v, &rows, 0, rows.len()) {
        return None;
    }
    let half = rows.len() / 2 + 1;
    if (1..size0).any(|column| !expressions_are_parallel(v, &rows, column, half)) {
        return None;
    }
    if rows.len() == TABULAR_PAIR {
        return (rows.get(1).map(Vec::len) == Some(size0)).then_some(size0);
    }
    let middle_rows = rows.get(1..rows.len().saturating_sub(1)).unwrap_or_default();
    if middle_rows.iter().any(|row| row.len() != size0) {
        return None;
    }
    (rows.last().map_or(0, Vec::len) <= size0).then_some(size0)
}

pub fn is_string_concat<'tree>(v: &Visitor<'tree>, node: Node<'tree>) -> bool {
    let mut is_string_literal = true;
    let mut is_format_string = false;
    let mut pending = vec![node];
    while let Some(current) = pending.pop() {
        match current.kind() {
            "string_literal" => {
                let text = v.text(current);
                let has_specifier = text.contains('%')
                    || text
                        .as_bytes()
                        .windows(3)
                        .any(|window| matches!(window, [b'{', digit, b'}'] if digit.is_ascii_digit()));
                is_format_string |= has_specifier;
            }
            "binary_expression"
                if current
                    .child_by_field_name("operator")
                    .is_some_and(|operator| v.text(operator) == "+") =>
            {
                pending.extend(named_children(current));
            }
            _ => is_string_literal = false,
        }
    }
    is_string_literal && is_format_string
}

pub fn is_format_method<'tree>(v: &Visitor<'tree>, arguments: &[Node<'tree>]) -> bool {
    arguments.len() >= 2 && arguments.first().is_some_and(|first| is_string_concat(v, *first))
}

// `addArguments`: `(a, b)`, en tabla de a pares, con la cadena de formato aparte o llenando.
pub fn add_arguments<'tree>(
    v: &mut Visitor<'tree>,
    arguments: &[Node<'tree>],
    plus_indent: Indent,
) -> Visited {
    v.builder.open(plus_indent);
    v.token("(")?;
    if !arguments.is_empty() {
        if arguments.len().is_multiple_of(2) && arguments_are_tabular(v, arguments) == Some(TABULAR_PAIR) {
            tabular_pairs(v, arguments)?;
        } else if is_format_method(v, arguments) {
            v.builder.break_op("", Indent::ZERO);
            v.builder.open(ZERO);
            if let Some((first, rest)) = arguments.split_first() {
                v.scan(*first)?;
                v.token(",")?;
                v.builder.break_op(" ", Indent::ZERO);
                v.builder.open(ZERO);
                arg_list(v, rest)?;
                v.builder.close();
            }
            v.builder.close();
        } else {
            v.builder.break_op("", Indent::ZERO);
            arg_list(v, arguments)?;
        }
    }
    v.token(")")?;
    v.builder.close();
    Ok(())
}

pub fn arg_list<'tree>(v: &mut Visitor<'tree>, arguments: &[Node<'tree>]) -> Visited {
    v.builder.open(ZERO);
    let fill_mode = if has_only_short_items(v, arguments) {
        FillMode::Independent
    } else {
        FillMode::Unified
    };
    for (position, argument) in arguments.iter().enumerate() {
        if position > 0 {
            v.token(",")?;
            v.builder.add_break(BreakOp::filled(fill_mode, " "));
        }
        v.scan(*argument)?;
    }
    v.builder.close();
    Ok(())
}

// Argumentos escritos de a pares, como una tabla de dos columnas: un par por línea.
fn tabular_pairs<'tree>(v: &mut Visitor<'tree>, arguments: &[Node<'tree>]) -> Visited {
    v.builder.forced_break();
    v.builder.open(ZERO);
    for (position, pair) in arguments.chunks(2).enumerate() {
        if position > 0 {
            v.token(",")?;
            v.builder.forced_break();
        }
        let [first, second] = pair else {
            continue;
        };
        v.builder.open(PLUS_FOUR);
        v.scan(*first)?;
        v.token(",")?;
        v.builder.break_op(" ", Indent::ZERO);
        v.scan(*second)?;
        v.builder.close();
    }
    v.builder.close();
    Ok(())
}
