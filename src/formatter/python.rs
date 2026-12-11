mod ast;
mod builders;
mod comments;
mod context;
mod convert;
mod expression;
mod parentheses;
mod pattern;
mod statement;
mod string;
mod trivia;

use std::collections::HashSet;

use tree_sitter::{Node, Parser, Tree};

use super::document::{Builder, LineMode, print};
use super::{FIRST_LINE, NO_TREE, Unparsable, line_of, syntax_error};
use crate::language::Language;
use crate::syntax::descendants;
use ast::{Ast, NodeId, Other, Span};
use comments::format::leading_node_comments;
use comments::placement::Placer;
use comments::suppression::is_suppression_comment;
use comments::visitor;
use context::{Formatted, Formatter, InterpolatedState, NodeLevel, TopLevelPosition, Unsupported};
use convert::Converter;
use statement::suite::{SuiteKind, fmt_suite};

const COMMENT: &str = "comment";
const BYTE_ORDER_MARK: char = '\u{feff}';
const NEWLINE: char = '\n';
const CARRIAGE_RETURN: char = '\r';
const SUPPRESSION: &str = "comentario que apaga el formateo";
const UNWRITTEN_COMMENT: &str = "comentario en un lugar que todavía no se escribe";
const START_OF_FILE: usize = 0;

fn unsupported_node(node: Node<'_>) -> Unparsable {
    Unparsable::UnsupportedSyntax {
        line: line_of(node),
        syntax: node.kind().to_owned(),
    }
}

fn unsupported_at(source: &str, unsupported: Unsupported) -> Unparsable {
    let before = source.get(..unsupported.offset).unwrap_or_default();
    Unparsable::UnsupportedSyntax {
        line: before.matches(NEWLINE).count().saturating_add(FIRST_LINE),
        syntax: unsupported.syntax.to_owned(),
    }
}

fn fmt_module(f: &mut Formatter<'_>, module: NodeId) -> Formatted {
    let Some(Other::Module { body }) = f.ast.other(module) else {
        return Ok(());
    };
    leading_node_comments(f, module);
    if body.is_empty() {
        if !f.comments.has_leading(module) && trivia::lines_after(f.source, START_OF_FILE) != 0 {
            f.line(LineMode::Empty);
        }
        return Ok(());
    }
    fmt_suite(f, body, SuiteKind::TopLevel)?;
    f.line(LineMode::Hard);
    Ok(())
}

// Formatea un archivo Python igual que `ruff format` sin configurar: se parsea con tree-sitter, se
// arma el mismo AST que el parser de ruff, y de ahí el mismo documento que ruff_python_formatter,
// que se imprime con un port de su impresor. Está en construcción: un archivo con sintaxis que
// todavía no se portó queda como está.
pub fn format(source: &str) -> Result<String, Unparsable> {
    format_without_byte_order_mark(source.strip_prefix(BYTE_ORDER_MARK).unwrap_or(source), false)
}

// Un `.pyi`: ruff lo formatea con las reglas de stubs de black, con menos líneas en blanco.
pub fn format_stub(source: &str) -> Result<String, Unparsable> {
    format_without_byte_order_mark(source.strip_prefix(BYTE_ORDER_MARK).unwrap_or(source), true)
}

fn format_without_byte_order_mark(source: &str, is_stub: bool) -> Result<String, Unparsable> {
    let tree = parse(&renamed_type_calls(source))?;
    let root = tree.root_node();
    let comment_ranges = comment_ranges_of(source, root);
    let mut converter = Converter::new(source);
    let module = convert::module(&mut converter, root).map_err(unsupported_node)?;
    let placer = Placer {
        ast: &converter.ast,
        source,
        comment_ranges: &comment_ranges,
        parenthesized: &converter.parenthesized,
    };
    let comments =
        visitor::collect(&placer, module).map_err(|unsupported| unsupported_at(source, unsupported))?;
    let mut formatter = Formatter {
        builder: Builder::default(),
        source,
        ast: &converter.ast,
        comments: &comments,
        parenthesized: &converter.parenthesized,
        comment_ranges: &comment_ranges,
        node_level: NodeLevel::TopLevel(TopLevelPosition::Other),
        indent_level: 0,
        docstring_quote: None,
        interpolated: InterpolatedState::Outside,
        handled_suppressions: Vec::new(),
        verbatim_ranges: Vec::new(),
        is_stub,
    };
    fmt_module(&mut formatter, module).map_err(|unsupported| unsupported_at(source, unsupported))?;
    if let Some(unwritten) = comments.first_unformatted() {
        return Err(unsupported_at(
            source,
            Unsupported {
                offset: unwritten.start,
                syntax: UNWRITTEN_COMMENT,
            },
        ));
    }
    if let Some(unhandled) = unhandled_suppression(&formatter, &comment_ranges) {
        return Err(unsupported_at(
            source,
            Unsupported {
                offset: unhandled.start,
                syntax: SUPPRESSION,
            },
        ));
    }
    let printed = print(&formatter.builder.finish())
        .map_err(|_invalid| Unparsable::Unsupported { line: FIRST_LINE })?;
    Ok(trivia::with_the_line_ending_of(source, &printed))
}

fn is_inside_an_expression(ast: &Ast, node: NodeId) -> bool {
    let mut current = Some(node);
    while let Some(ancestor) = current {
        if ast.expr(ancestor).is_some() {
            return true;
        }
        if ast.stmt(ancestor).is_some() {
            return false;
        }
        current = ast.parent(ancestor);
    }
    false
}

// Un comentario que apaga el formateo y que ningún tramo escrito tal cual cubrió: el archivo
// queda como está. Adentro de una expresión ruff no lo respeta y lo escribe como cualquier otro.
fn unhandled_suppression(formatter: &Formatter<'_>, comment_ranges: &[Span]) -> Option<Span> {
    let inside_expressions: HashSet<usize> = formatter
        .comments
        .with_owners()
        .filter(|(owner, _)| is_inside_an_expression(formatter.ast, *owner))
        .map(|(_, comment)| comment.span.start)
        .collect();
    comment_ranges.iter().copied().find(|comment| {
        is_suppression_comment(formatter.text_of(*comment))
            && !inside_expressions.contains(&comment.start)
            && !formatter.handled_suppressions.contains(&comment.start)
            && !formatter
                .verbatim_ranges
                .iter()
                .any(|range| range.start <= comment.start && comment.end <= range.end)
    })
}

// Los comentarios del archivo en orden. tree-sitter deja adentro el `\r` de un salto de línea de
// Windows, que no es parte del comentario.
fn comment_ranges_of(source: &str, root: Node<'_>) -> Vec<Span> {
    descendants(root)
        .into_iter()
        .filter(|node| node.kind() == COMMENT)
        .map(|node| {
            let text = source.get(node.byte_range()).unwrap_or_default();
            let length = text.trim_end_matches(CARRIAGE_RETURN).len();
            Span::new(node.start_byte(), node.start_byte().saturating_add(length))
        })
        .collect()
}

const TYPE_CALL: &str = "type(";
const RENAMED_TYPE_CALL: &str = "typo(";

// tree-sitter toma `type(x).y = 1` por un alias de tipo; con otro nombre del mismo largo lo lee
// como la llamada que es. Sólo se usa para parsear: el texto de los nombres sale del fuente.
fn renamed_type_calls(source: &str) -> String {
    let mut renamed = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(index) = rest.find(TYPE_CALL) {
        let before = rest.get(..index).unwrap_or_default();
        renamed.push_str(before);
        let is_call_name = before
            .chars()
            .next_back()
            .is_none_or(|previous| !(previous.is_alphanumeric() || previous == '_'));
        renamed.push_str(if is_call_name {
            RENAMED_TYPE_CALL
        } else {
            TYPE_CALL
        });
        rest = rest
            .get(index.saturating_add(TYPE_CALL.len())..)
            .unwrap_or_default();
    }
    renamed.push_str(rest);
    renamed
}

fn parse(source: &str) -> Result<Tree, Unparsable> {
    let mut parser = Parser::new();
    let grammar = Language::Python.grammar().ok_or(NO_TREE)?;
    parser.set_language(&grammar).map_err(|_| NO_TREE)?;
    let tree = parser.parse(source, None).ok_or(NO_TREE)?;
    if tree.root_node().has_error() {
        return Err(syntax_error(&tree));
    }
    Ok(tree)
}

#[cfg(test)]
mod tests;
