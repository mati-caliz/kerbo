use tree_sitter::Node;

use super::declarations::add_body_declarations;
use super::methods::visit_formals;
use super::modifiers::type_declaration_modifiers;
use super::types::type_parameters_rest;
use super::{PLUS_FOUR, Visited, Visitor, ZERO, child_of_kind, named_children};
use crate::formatter::java::doc::Indent;

// `visitRecordDeclaration`: `record R<T>(componentes) implements I` y el cuerpo.
pub fn visit_record_declaration<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.record_markdown_javadoc(node);
    v.sync(node)?;
    type_declaration_modifiers(v, child_of_kind(node, "modifiers"))?;
    let interfaces = node
        .child_by_field_name("interfaces")
        .and_then(|clause| child_of_kind(clause, "type_list"))
        .map(named_children)
        .unwrap_or_default();
    v.token("record")?;
    v.builder.space();
    let name = node
        .child_by_field_name("name")
        .ok_or_else(|| Visitor::unsupported(node))?;
    v.token(v.text(name))?;
    let type_parameters = node.child_by_field_name("type_parameters");
    if type_parameters.is_some() {
        v.token("<")?;
    }
    v.builder.open(PLUS_FOUR);
    if let Some(type_parameters) = type_parameters {
        let indent = if interfaces.is_empty() { ZERO } else { PLUS_FOUR };
        type_parameters_rest(v, type_parameters, indent)?;
    }
    let components = node
        .child_by_field_name("parameters")
        .map(named_children)
        .unwrap_or_default();
    v.token("(")?;
    if !components.is_empty() {
        v.builder.break_to_fill("");
    }
    visit_formals(v, &components)?;
    v.token(")")?;
    record_interfaces(v, &interfaces)?;
    v.builder.close();
    let body = node
        .child_by_field_name("body")
        .ok_or_else(|| Visitor::unsupported(node))?;
    add_body_declarations(v, &named_children(body))?;
    v.drop_empty_declarations()
}

fn record_interfaces<'tree>(v: &mut Visitor<'tree>, interfaces: &[Node<'tree>]) -> Visited {
    if interfaces.is_empty() {
        return Ok(());
    }
    v.builder.break_to_fill(" ");
    v.builder
        .open(if interfaces.len() > 1 { PLUS_FOUR } else { ZERO });
    v.token("implements")?;
    v.builder.space();
    for (position, interface) in interfaces.iter().enumerate() {
        if position > 0 {
            v.token(",")?;
            v.builder.break_op(" ", Indent::ZERO);
        }
        v.scan(*interface)?;
    }
    v.builder.close();
    Ok(())
}

// `visitAnnotationType`: `@interface Nombre` y el cuerpo.
pub fn visit_annotation_type<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.record_markdown_javadoc(node);
    v.sync(node)?;
    v.builder.open(ZERO);
    type_declaration_modifiers(v, child_of_kind(node, "modifiers"))?;
    v.builder.open(ZERO);
    v.token("@")?;
    v.token("interface")?;
    v.builder.break_op(" ", Indent::ZERO);
    let name = node
        .child_by_field_name("name")
        .ok_or_else(|| Visitor::unsupported(node))?;
    v.token(v.text(name))?;
    v.builder.close();
    v.builder.close();
    let body = node
        .child_by_field_name("body")
        .ok_or_else(|| Visitor::unsupported(node))?;
    add_body_declarations(v, &named_children(body))?;
    v.builder.guess_token(";")?;
    Ok(())
}
