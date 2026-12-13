use tree_sitter::Node;

use super::{PLUS_FOUR, Visited, Visitor, ZERO};
use crate::formatter::java::doc::{BreakOp, BreakTag, FillMode, Indent, Op};

const NON_SEALED: &str = "non-sealed";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnnotationOrModifier<'tree> {
    Modifier(&'tree str),
    Annotation(Node<'tree>),
}

fn is_annotation(node: Node<'_>) -> bool {
    matches!(node.kind(), "annotation" | "marker_annotation")
}

fn break_op(fill_mode: FillMode, flat: &'static str, tag: Option<&BreakTag>) -> Op {
    Op::Break(BreakOp {
        fill_mode,
        flat,
        plus_indent: Indent::ZERO,
        tag: tag.cloned(),
    })
}

fn break_list(tag: Option<&BreakTag>) -> Vec<Op> {
    vec![break_op(FillMode::Unified, " ", tag)]
}

fn force_break_list(tag: Option<&BreakTag>) -> Vec<Op> {
    vec![break_op(FillMode::Forced, "", tag)]
}

fn break_fill_list() -> Vec<Op> {
    vec![
        Op::Open(ZERO),
        break_op(FillMode::Independent, " ", None),
        Op::Close,
    ]
}

pub fn add_all(v: &mut Visitor<'_>, ops: Vec<Op>) {
    for op in ops {
        match op {
            Op::Open(indent) => v.builder.open(indent),
            Op::Close => v.builder.close(),
            Op::Break(break_op) => {
                v.builder.add_break(break_op);
            }
            Op::Space => v.builder.space(),
            Op::Token(_) | Op::Tok(_) => {}
        }
    }
}

pub fn is_type_annotation<'tree>(v: &Visitor<'tree>, annotation: Node<'tree>) -> bool {
    annotation
        .child_by_field_name("name")
        .filter(|name| name.kind() == "identifier")
        .is_some_and(|name| v.type_annotation_simple_names.contains(v.text(name)))
}

// `splitModifiers`: modificadores y anotaciones en el orden del fuente; las anotaciones de tipo
// conocidas (`@Nullable` de jspecify o de checker) que quedan al final van con el tipo.
pub fn split_modifiers<'tree>(
    v: &Visitor<'tree>,
    modifiers: Option<Node<'tree>>,
) -> (Vec<AnnotationOrModifier<'tree>>, Vec<Node<'tree>>) {
    let Some(modifiers) = modifiers else {
        return (Vec::new(), Vec::new());
    };
    let mut cursor = modifiers.walk();
    let mut items: Vec<AnnotationOrModifier<'tree>> = modifiers
        .children(&mut cursor)
        .filter(|child| !child.is_extra())
        .map(|child| {
            if is_annotation(child) {
                AnnotationOrModifier::Annotation(child)
            } else {
                AnnotationOrModifier::Modifier(v.text(child))
            }
        })
        .collect();
    let mut type_annotations = Vec::new();
    while let Some(AnnotationOrModifier::Annotation(annotation)) = items.last().copied() {
        if !is_type_annotation(v, annotation) {
            break;
        }
        type_annotations.push(annotation);
        items.pop();
    }
    type_annotations.reverse();
    (items, type_annotations)
}

pub fn format_annotation_or_modifier<'tree>(
    v: &mut Visitor<'tree>,
    item: AnnotationOrModifier<'tree>,
) -> Visited {
    match item {
        AnnotationOrModifier::Modifier(NON_SEALED) => {
            v.token("non")?;
            v.token("-")?;
            v.token("sealed")
        }
        AnnotationOrModifier::Modifier(text) => v.token(text),
        AnnotationOrModifier::Annotation(annotation) => v.scan(annotation),
    }
}

// `visitModifiers`: primero las anotaciones (una por línea o en fila), después los
// modificadores, que se llenan de corrido. Devuelve las anotaciones de tipo del final.
pub fn visit_modifiers<'tree>(
    v: &mut Visitor<'tree>,
    modifiers: Option<Node<'tree>>,
    direction: Direction,
    declaration_annotation_break: Option<&BreakTag>,
) -> Result<Vec<Node<'tree>>, super::Failure> {
    let (items, type_annotations) = split_modifiers(v, modifiers);
    if items.is_empty() {
        return Ok(type_annotations);
    }
    let annotation_break = |tag: Option<&BreakTag>| match direction {
        Direction::Vertical => force_break_list(tag),
        Direction::Horizontal => break_list(tag),
    };
    let mut remaining = items.into_iter().peekable();
    v.builder.open(ZERO);
    let mut after_first_token = false;
    let mut last_was_annotation = false;
    while let Some(AnnotationOrModifier::Annotation(annotation)) = remaining.peek().copied() {
        if after_first_token {
            add_all(v, annotation_break(declaration_annotation_break));
        }
        remaining.next();
        v.scan(annotation)?;
        after_first_token = true;
        last_was_annotation = true;
    }
    v.builder.close();
    if remaining.peek().is_none() {
        add_all(v, annotation_break(declaration_annotation_break));
        return Ok(type_annotations);
    }
    if last_was_annotation {
        add_all(v, annotation_break(declaration_annotation_break));
    }
    v.builder.open(ZERO);
    let mut after_first_modifier = false;
    for item in remaining {
        if after_first_modifier {
            add_all(v, break_fill_list());
        }
        format_annotation_or_modifier(v, item)?;
        after_first_modifier = true;
    }
    v.builder.close();
    add_all(v, break_fill_list());
    Ok(type_annotations)
}

pub fn visit_annotations<'tree>(
    v: &mut Visitor<'tree>,
    annotations: &[Node<'tree>],
    break_after: bool,
) -> Visited {
    if annotations.is_empty() {
        return Ok(());
    }
    for (position, annotation) in annotations.iter().enumerate() {
        if position > 0 {
            v.builder.break_to_fill(" ");
        }
        v.scan(*annotation)?;
    }
    if break_after {
        v.builder.break_to_fill(" ");
    }
    Ok(())
}

pub fn vertical_annotations<'tree>(v: &mut Visitor<'tree>, annotations: &[Node<'tree>]) -> Visited {
    for annotation in annotations {
        v.builder.forced_break();
        v.scan(*annotation)?;
        v.builder.forced_break();
    }
    Ok(())
}

pub fn type_declaration_modifiers<'tree>(v: &mut Visitor<'tree>, modifiers: Option<Node<'tree>>) -> Visited {
    let type_annotations = visit_modifiers(v, modifiers, Direction::Vertical, None)?;
    vertical_annotations(v, &type_annotations)
}

pub fn visit_annotation<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let name = node
        .child_by_field_name("name")
        .ok_or_else(|| Visitor::unsupported(node))?;
    let arguments = node.child_by_field_name("arguments");
    let values: Vec<Node<'tree>> = arguments
        .map(|list| {
            let mut cursor = list.walk();
            list.named_children(&mut cursor)
                .filter(|child| !child.is_extra())
                .collect()
        })
        .unwrap_or_default();
    if let [value] = values.as_slice()
        && value.kind() != "element_value_pair"
    {
        return visit_single_member_annotation(v, name, *value);
    }
    v.builder.open(ZERO);
    v.token("@")?;
    v.scan(name)?;
    if values.is_empty() {
        if v.peek_is("(") {
            v.token("(")?;
            v.token(")")?;
        }
        v.builder.close();
        return Ok(());
    }
    v.builder.open(PLUS_FOUR);
    v.token("(")?;
    v.builder.break_op("", Indent::ZERO);
    let has_array_initializer = values.iter().any(|value| {
        value.kind() == "element_value_pair"
            && value
                .child_by_field_name("value")
                .is_some_and(|inner| inner.kind() == "element_value_array_initializer")
    });
    for (position, value) in values.iter().enumerate() {
        if position > 0 {
            v.token(",")?;
            if has_array_initializer {
                v.builder.forced_break();
            } else {
                v.builder.break_op(" ", Indent::ZERO);
            }
        }
        if value.kind() == "element_value_pair" {
            visit_annotation_argument(v, *value)?;
        } else {
            v.scan(*value)?;
        }
    }
    v.token(")")?;
    v.builder.close();
    v.builder.close();
    Ok(())
}

pub fn visit_single_member_annotation<'tree>(
    v: &mut Visitor<'tree>,
    name: Node<'tree>,
    value: Node<'tree>,
) -> Visited {
    let is_array_initializer = value.kind() == "element_value_array_initializer";
    v.builder
        .open(if is_array_initializer { ZERO } else { PLUS_FOUR });
    v.token("@")?;
    v.scan(name)?;
    v.token("(")?;
    if !is_array_initializer {
        v.builder.break_op("", Indent::ZERO);
    }
    v.scan(value)?;
    v.builder.close();
    v.token(")")
}

pub fn visit_annotation_argument<'tree>(v: &mut Visitor<'tree>, pair: Node<'tree>) -> Visited {
    let (Some(key), Some(value)) = (pair.child_by_field_name("key"), pair.child_by_field_name("value"))
    else {
        return Err(Visitor::unsupported(pair));
    };
    let is_array_initializer = value.kind() == "element_value_array_initializer";
    v.sync(pair)?;
    v.builder
        .open(if is_array_initializer { ZERO } else { PLUS_FOUR });
    v.scan(key)?;
    v.builder.space();
    v.token("=")?;
    if is_array_initializer {
        v.builder.space();
    } else {
        v.builder.break_op(" ", Indent::ZERO);
    }
    v.scan(value)?;
    v.builder.close();
    Ok(())
}
