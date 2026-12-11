use tree_sitter::Node;

use super::expressions::{expression, expression_or_tuple};
use super::{Converter, Outcome, field, named, token};
use crate::formatter::python::ast::{Conversion, Data, DebugText, NodeId, Other, Span};

const STRING_START: &str = "string_start";
const STRING_END: &str = "string_end";
const INTERPOLATION: &str = "interpolation";
const FORMAT_EXPRESSION: &str = "format_expression";
const NAMED_EXPRESSION: &str = "named_expression";
const EQUALS: &str = "=";
const WALRUS: &str = ":=";
const OPENING_BRACE: &str = "{";
const CONVERSION_FIELD: &str = "type_conversion";
const FORMAT_SPEC_FIELD: &str = "format_specifier";
const COLON_LENGTH: usize = 1;
const CLOSING_BRACE_LENGTH: usize = 1;
const TRIPLE_QUOTES: [&str; 2] = ["\"\"\"", "'''"];
const TRIPLE_QUOTES_LENGTH: usize = 3;
const SINGLE_QUOTE_LENGTH: usize = 1;

fn add_other(converter: &mut Converter<'_>, span: Span, other: Other) -> NodeId {
    converter.ast.add(span, Data::Other(other))
}

fn conversion_of(converter: &Converter<'_>, node: Option<Node<'_>>) -> Conversion {
    match node.map(|conversion| converter.text(conversion)) {
        Some("!s") => Conversion::Str,
        Some("!a") => Conversion::Ascii,
        Some("!r") => Conversion::Repr,
        _ => Conversion::None,
    }
}

fn debug_text_of(node: Node<'_>, expression_span: Span) -> Option<DebugText> {
    token(node, EQUALS)?;
    let opening = token(node, OPENING_BRACE)?;
    let after_debug = [CONVERSION_FIELD, FORMAT_SPEC_FIELD]
        .iter()
        .filter_map(|name| node.child_by_field_name(name))
        .map(|following| following.start_byte())
        .min()
        .unwrap_or_else(|| node.end_byte().saturating_sub(CLOSING_BRACE_LENGTH));
    Some(DebugText {
        leading: Span::new(opening.end_byte(), expression_span.start),
        trailing: Span::new(expression_span.end, after_debug),
    })
}

fn interpolation<'tree>(converter: &mut Converter<'_>, node: Node<'tree>) -> Outcome<'tree> {
    let expression_node = field(node, "expression")?;
    if expression_node.kind() == NAMED_EXPRESSION {
        return walrus_as_format_spec(converter, node, expression_node);
    }
    let expression = expression_or_tuple(converter, expression_node)?;
    let expression_span = converter.ast.span(expression);
    let debug_text = debug_text_of(node, expression_span);
    let conversion = conversion_of(converter, node.child_by_field_name(CONVERSION_FIELD));
    let format_spec = match node.child_by_field_name(FORMAT_SPEC_FIELD) {
        Some(specifier) => Some(format_spec(converter, specifier)?),
        None => None,
    };
    Ok(add_other(
        converter,
        Span::new(node.start_byte(), node.end_byte()),
        Other::Interpolation {
            expression,
            debug_text,
            conversion,
            format_spec,
        },
    ))
}

// `{a := 1}` es `a` con el formato `= 1`: los dos puntos de adentro empiezan el formato.
fn walrus_as_format_spec<'tree>(
    converter: &mut Converter<'_>,
    node: Node<'tree>,
    walrus: Node<'tree>,
) -> Outcome<'tree> {
    let operator = token(walrus, WALRUS).ok_or(node)?;
    let content = Span::new(
        operator.start_byte().saturating_add(COLON_LENGTH),
        node.end_byte().saturating_sub(CLOSING_BRACE_LENGTH),
    );
    if converter.text(walrus).contains(['{', '}']) || token(node, EQUALS).is_some() {
        return Err(node);
    }
    let expression = expression(converter, field(walrus, "name")?)?;
    let elements = elements_between(converter, content, &[])?;
    let spec = add_other(converter, content, Other::FormatSpec { elements });
    Ok(add_other(
        converter,
        span_of(node),
        Other::Interpolation {
            expression,
            debug_text: None,
            conversion: Conversion::None,
            format_spec: Some(spec),
        },
    ))
}

fn span_of(node: Node<'_>) -> Span {
    Span::new(node.start_byte(), node.end_byte())
}

fn format_spec<'tree>(converter: &mut Converter<'_>, specifier: Node<'tree>) -> Outcome<'tree> {
    let content = Span::new(
        specifier.start_byte().saturating_add(COLON_LENGTH),
        specifier.end_byte(),
    );
    let nested: Vec<Node<'tree>> = named(specifier)
        .into_iter()
        .filter(|child| child.kind() == FORMAT_EXPRESSION)
        .collect();
    let elements = elements_between(converter, content, &nested)?;
    Ok(add_other(converter, content, Other::FormatSpec { elements }))
}

fn elements_between<'tree>(
    converter: &mut Converter<'_>,
    content: Span,
    interpolations: &[Node<'tree>],
) -> Outcome<'tree, Vec<NodeId>> {
    let mut elements = Vec::new();
    let mut cursor = content.start;
    for node in interpolations {
        push_literal(converter, &mut elements, Span::new(cursor, node.start_byte()));
        elements.push(interpolation(converter, *node)?);
        cursor = node.end_byte();
    }
    push_literal(converter, &mut elements, Span::new(cursor, content.end));
    Ok(elements)
}

fn push_literal(converter: &mut Converter<'_>, elements: &mut Vec<NodeId>, span: Span) {
    if span.start < span.end {
        elements.push(add_other(converter, span, Other::InterpolatedLiteral));
    }
}

pub fn fstring_part<'tree>(converter: &mut Converter<'_>, literal: Node<'tree>) -> Outcome<'tree> {
    let children = named(literal);
    let start = children
        .iter()
        .find(|child| child.kind() == STRING_START)
        .ok_or(literal)?;
    children
        .iter()
        .find(|child| child.kind() == STRING_END)
        .ok_or(literal)?;
    let nested: Vec<Node<'tree>> = children
        .iter()
        .copied()
        .filter(|child| child.kind() == INTERPOLATION)
        .collect();
    let closing_quotes_length = if TRIPLE_QUOTES
        .iter()
        .any(|quotes| converter.text(*start).ends_with(quotes))
    {
        TRIPLE_QUOTES_LENGTH
    } else {
        SINGLE_QUOTE_LENGTH
    };
    let content = Span::new(
        start.end_byte(),
        literal.end_byte().saturating_sub(closing_quotes_length),
    );
    let elements = elements_between(converter, content, &nested)?;
    Ok(converter.other(literal, Other::FStringPart { elements }))
}
