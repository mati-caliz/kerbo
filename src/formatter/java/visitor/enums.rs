use tree_sitter::Node;

use super::arguments::add_arguments;
use super::declarations::{add_body_declarations, add_members};
use super::modifiers::type_declaration_modifiers;
use super::types::is_annotation;
use super::{PLUS_FOUR, PLUS_TWO, Visited, Visitor, ZERO, child_of_kind, named_children};
use crate::formatter::java::doc::Indent;
use crate::formatter::java::output::BlankLineWanted;

const SEMICOLON: &str = ";";

// `visitEnumDeclaration`: el encabezado, las constantes una por línea y después los miembros.
pub fn visit_enum_declaration<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.record_markdown_javadoc(node);
    v.sync(node)?;
    v.builder.open(ZERO);
    type_declaration_modifiers(v, child_of_kind(node, "modifiers"))?;
    v.builder.open(PLUS_FOUR);
    v.token("enum")?;
    v.builder.break_op(" ", Indent::ZERO);
    let name = node
        .child_by_field_name("name")
        .ok_or_else(|| Visitor::unsupported(node))?;
    v.token(v.text(name))?;
    v.builder.close();
    v.builder.close();
    enum_interfaces(v, node)?;
    v.builder.space();
    v.token_break_trailing_comment("{", PLUS_TWO)?;
    let body = node
        .child_by_field_name("body")
        .ok_or_else(|| Visitor::unsupported(node))?;
    let constants: Vec<Node<'tree>> = named_children(body)
        .into_iter()
        .filter(|child| child.kind() == "enum_constant")
        .collect();
    let members = child_of_kind(body, "enum_body_declarations")
        .map(named_children)
        .unwrap_or_default();
    if constants.is_empty() && members.is_empty() {
        empty_enum_body(v)?;
    } else {
        enum_body(v, &constants, &members)?;
    }
    v.builder.guess_token(SEMICOLON)?;
    Ok(())
}

fn enum_interfaces<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    let interfaces = node
        .child_by_field_name("interfaces")
        .and_then(|clause| child_of_kind(clause, "type_list"))
        .map(named_children)
        .unwrap_or_default();
    if interfaces.is_empty() {
        return Ok(());
    }
    v.builder.open(PLUS_FOUR);
    v.builder.break_op(" ", Indent::ZERO);
    v.builder.open(PLUS_FOUR);
    v.token("implements")?;
    v.builder.break_op(" ", Indent::ZERO);
    v.builder.open(ZERO);
    for (position, interface) in interfaces.iter().enumerate() {
        if position > 0 {
            v.token(",")?;
            v.builder.break_to_fill(" ");
        }
        v.scan(*interface)?;
    }
    v.builder.close();
    v.builder.close();
    v.builder.close();
    Ok(())
}

fn empty_enum_body(v: &mut Visitor<'_>) -> Visited {
    if v.peek_is(SEMICOLON) {
        v.builder.open(PLUS_TWO);
        v.builder.forced_break();
        v.token(SEMICOLON)?;
        v.builder.forced_break();
        v.drop_empty_declarations()?;
        v.builder.close();
        v.builder.open(ZERO);
        v.builder.forced_break();
        v.blank_line_wanted(BlankLineWanted::No);
        v.token_indented("}", PLUS_TWO)?;
    } else {
        v.builder.open(ZERO);
        v.blank_line_wanted(BlankLineWanted::No);
        v.token("}")?;
    }
    v.builder.close();
    Ok(())
}

fn enum_body<'tree>(v: &mut Visitor<'tree>, constants: &[Node<'tree>], members: &[Node<'tree>]) -> Visited {
    v.builder.open(PLUS_TWO);
    v.blank_line_wanted(BlankLineWanted::No);
    v.builder.forced_break();
    v.builder.open(ZERO);
    for (position, constant) in constants.iter().enumerate() {
        if position > 0 {
            v.token(",")?;
            v.builder.forced_break();
            v.blank_line_wanted(BlankLineWanted::Preserve);
        }
        v.mark_for_partial_format();
        visit_enum_constant(v, *constant)?;
    }
    if v.peek_is(",") {
        v.token(",")?;
        v.builder.forced_break();
    }
    v.builder.close();
    v.builder.close();
    if v.peek_is(SEMICOLON) {
        v.builder.open(PLUS_TWO);
        v.token(SEMICOLON)?;
        v.builder.forced_break();
        v.drop_empty_declarations()?;
        v.builder.close();
    }
    v.builder.open(ZERO);
    add_members(v, members)?;
    v.builder.forced_break();
    v.blank_line_wanted(BlankLineWanted::No);
    v.token_indented("}", PLUS_TWO)?;
    v.builder.close();
    Ok(())
}

// `visitEnumConstantDeclaration`: las anotaciones una por línea, el nombre, los argumentos y el
// cuerpo.
fn visit_enum_constant<'tree>(v: &mut Visitor<'tree>, constant: Node<'tree>) -> Visited {
    v.record_markdown_javadoc(constant);
    v.sync(constant)?;
    let annotations: Vec<Node<'tree>> = child_of_kind(constant, "modifiers")
        .map(named_children)
        .unwrap_or_default()
        .into_iter()
        .filter(|child| is_annotation(*child))
        .collect();
    for annotation in annotations {
        v.scan(annotation)?;
        v.builder.forced_break();
    }
    let name = constant
        .child_by_field_name("name")
        .ok_or_else(|| Visitor::unsupported(constant))?;
    v.sync(name)?;
    v.token(v.text(name))?;
    let arguments = constant
        .child_by_field_name("arguments")
        .map(named_children)
        .unwrap_or_default();
    if arguments.is_empty() {
        v.builder.guess_token("(")?;
        v.builder.guess_token(")")?;
    } else {
        add_arguments(v, &arguments, PLUS_FOUR)?;
    }
    if let Some(body) = constant.child_by_field_name("body") {
        add_body_declarations(v, &named_children(body))?;
    }
    Ok(())
}
