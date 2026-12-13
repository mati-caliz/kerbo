use super::members::declare_one;
use super::members::{Declaration, DeclarationKind, field_annotation_direction};
use super::modifiers::Direction;
use super::statements::visit_block;
use super::statements::{BlankLines, BlockOptions};
use super::types::add_type_arguments;
use super::types::extract_dims;
use super::{PLUS_FOUR, Visited, Visitor, ZERO, child_of_kind, named_children};
use crate::formatter::java::doc::Indent;
use tree_sitter::Node;

const LAMBDA_BLOCK: BlockOptions = BlockOptions {
    collapse_empty: true,
    leading: BlankLines::Remove,
    trailing: BlankLines::Remove,
};

// `visitLambdaExpression`: los parámetros, `->` y el cuerpo, que si es una expresión puede
// pasar a la línea siguiente.
pub fn visit_lambda<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let (Some(parameters), Some(body)) = (
        node.child_by_field_name("parameters"),
        node.child_by_field_name("body"),
    ) else {
        return Err(Visitor::unsupported(node));
    };
    let statement_body = body.kind() == "block";
    let parens = v.peek_is("(");
    v.builder.open(if parens { PLUS_FOUR } else { ZERO });
    if parens {
        v.token("(")?;
    }
    let parameter_list = if parameters.kind() == "identifier" {
        vec![parameters]
    } else {
        named_children(parameters)
    };
    for (position, parameter) in parameter_list.iter().enumerate() {
        if position > 0 {
            v.token(",")?;
            v.builder.break_op(" ", Indent::ZERO);
        }
        visit_lambda_parameter(v, *parameter)?;
    }
    if parens {
        v.token(")")?;
    }
    v.builder.close();
    v.builder.space();
    v.builder.op("->")?;
    v.builder.open(if statement_body { ZERO } else { PLUS_FOUR });
    if statement_body {
        v.builder.space();
        visit_block(v, body, LAMBDA_BLOCK)?;
    } else {
        v.builder.break_op(" ", Indent::ZERO);
        v.scan(body)?;
    }
    v.builder.close();
    Ok(())
}

pub fn visit_lambda_parameter<'tree>(v: &mut Visitor<'tree>, parameter: Node<'tree>) -> Visited {
    if parameter.kind() == "identifier" {
        v.sync(parameter)?;
        return declare_one(
            v,
            Declaration {
                kind: DeclarationKind::None,
                direction: Direction::Horizontal,
                modifiers: None,
                type_node: None,
                name: Some(parameter),
                dims: Vec::new(),
                initializer: None,
                equals: "=",
                trailing: Some(";"),
            },
        );
    }
    if parameter.kind() != "formal_parameter" {
        return Err(Visitor::unsupported(parameter));
    }
    let modifiers = child_of_kind(parameter, "modifiers");
    let type_node = parameter
        .child_by_field_name("type")
        .ok_or_else(|| Visitor::unsupported(parameter))?;
    v.sync(parameter)?;
    let (base, dims) = extract_dims(type_node);
    declare_one(
        v,
        Declaration {
            kind: DeclarationKind::None,
            direction: field_annotation_direction(modifiers),
            modifiers,
            type_node: Some(base),
            name: parameter
                .child_by_field_name("name")
                .filter(|name| name.kind() == "identifier"),
            dims,
            initializer: None,
            equals: "=",
            trailing: Some(";"),
        },
    )
}

pub fn visit_method_reference<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    let children = named_children(node);
    let qualifier = children
        .first()
        .copied()
        .ok_or_else(|| Visitor::unsupported(node))?;
    let type_arguments = children
        .iter()
        .copied()
        .find(|child| child.kind() == "type_arguments");
    let name = children
        .iter()
        .skip(1)
        .copied()
        .find(|child| child.kind() == "identifier");
    v.builder.open(PLUS_FOUR);
    v.scan(qualifier)?;
    v.builder.break_op("", Indent::ZERO);
    v.builder.op("::")?;
    add_type_arguments(v, type_arguments, PLUS_FOUR)?;
    match name {
        Some(name) => v.token(v.text(name))?,
        None => v.token("new")?,
    }
    v.builder.close();
    Ok(())
}
