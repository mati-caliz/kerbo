use tree_sitter::Node;

use super::types::is_annotation;
use super::{PLUS_FOUR, PLUS_TWO, Visited, Visitor, named_children};
use crate::formatter::java::output::BlankLineWanted;

// `visitModule`: las anotaciones, `open module nombre` y una directiva por línea, con una línea
// en blanco entre directivas de distinto tipo.
pub fn visit_module<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.record_markdown_javadoc(node);
    v.sync(node)?;
    for annotation in named_children(node)
        .into_iter()
        .filter(|child| is_annotation(*child))
    {
        v.scan(annotation)?;
        v.builder.forced_break();
    }
    if v.peek_is("open") {
        v.token("open")?;
        v.builder.space();
    }
    v.token("module")?;
    v.builder.space();
    let name = node
        .child_by_field_name("name")
        .ok_or_else(|| Visitor::unsupported(node))?;
    v.scan(name)?;
    v.builder.space();
    let directives = node
        .child_by_field_name("body")
        .map(named_children)
        .unwrap_or_default();
    if directives.is_empty() {
        v.token_break_trailing_comment("{", PLUS_TWO)?;
        v.blank_line_wanted(BlankLineWanted::No);
        return v.token_indented("}", PLUS_TWO);
    }
    v.builder.open(PLUS_TWO);
    v.token("{")?;
    v.builder.forced_break();
    let mut previous_kind: Option<&str> = None;
    for directive in directives {
        v.mark_for_partial_format();
        let changes_kind = previous_kind.is_some_and(|kind| kind != directive.kind());
        v.blank_line_wanted(if changes_kind {
            BlankLineWanted::Yes
        } else {
            BlankLineWanted::No
        });
        v.builder.forced_break();
        visit_directive(v, directive)?;
        previous_kind = Some(directive.kind());
    }
    v.builder.close();
    v.builder.forced_break();
    v.token("}")
}

fn visit_directive<'tree>(v: &mut Visitor<'tree>, directive: Node<'tree>) -> Visited {
    v.sync(directive)?;
    let children: Vec<Node<'tree>> = named_children(directive)
        .into_iter()
        .filter(|child| child.kind() != "requires_modifier")
        .collect();
    let Some((name, items)) = children.split_first() else {
        return Err(Visitor::unsupported(directive));
    };
    match directive.kind() {
        "requires_module_directive" => visit_requires(v, *name),
        "uses_module_directive" => visit_listed(v, "uses", *name, None),
        "exports_module_directive" => visit_listed(v, "exports", *name, Some(("to", items))),
        "opens_module_directive" => visit_listed(v, "opens", *name, Some(("to", items))),
        "provides_module_directive" => visit_listed(v, "provides", *name, Some(("with", items))),
        _ => Err(Visitor::unsupported(directive)),
    }
}

fn visit_requires<'tree>(v: &mut Visitor<'tree>, module: Node<'tree>) -> Visited {
    v.token("requires")?;
    v.builder.space();
    while v.peek_is("static") || v.peek_is("transitive") {
        let modifier = if v.peek_is("static") {
            "static"
        } else {
            "transitive"
        };
        v.token(modifier)?;
        v.builder.space();
    }
    v.scan(module)?;
    v.token(";")
}

// `visitDirective`: `exports a.b to c, d;`, con cada elemento de la lista en su línea.
fn visit_listed<'tree>(
    v: &mut Visitor<'tree>,
    keyword: &str,
    name: Node<'tree>,
    list: Option<(&str, &[Node<'tree>])>,
) -> Visited {
    v.token(keyword)?;
    v.builder.space();
    v.scan(name)?;
    let Some((separator, items)) = list.filter(|(_, items)| !items.is_empty()) else {
        return v.token(";");
    };
    v.builder.open(PLUS_FOUR);
    v.builder.space();
    v.token(separator)?;
    v.builder.forced_break();
    for (position, item) in items.iter().enumerate() {
        if position > 0 {
            v.token(",")?;
            v.builder.forced_break();
        }
        v.scan(*item)?;
    }
    v.token(";")?;
    v.builder.close();
    Ok(())
}
