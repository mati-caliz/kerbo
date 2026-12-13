use super::arguments::{add_arguments, has_only_short_items};
use super::declarations::add_body_declarations;
use super::dot::visit_dot;
use super::dot_prefix::handle_log_statement;
use super::types::add_type_arguments;
use tree_sitter::Node;

use super::{PLUS_FOUR, Visited, Visitor, ZERO, named_children};
use crate::formatter::java::doc::{BreakOp, FillMode, Indent, new_tag};

const ASSIGNMENT_PRECEDENCE: u8 = 1;

// `TreeInfo.opPrec` de javac para los operadores binarios.
fn precedence(operator: &str) -> u8 {
    match operator {
        "||" => 4,
        "&&" => 5,
        "|" => 6,
        "^" => 7,
        "&" => 8,
        "==" | "!=" => 9,
        "<" | ">" | "<=" | ">=" => 10,
        "<<" | ">>" | ">>>" => 11,
        "+" | "-" => 12,
        "*" | "/" | "%" => 13,
        _ => ASSIGNMENT_PRECEDENCE,
    }
}

pub fn operator_of<'tree>(v: &Visitor<'tree>, node: Node<'tree>) -> &'tree str {
    node.child_by_field_name("operator")
        .map(|operator| v.text(operator))
        .unwrap_or_default()
}

// Los operandos y operadores de una cadena binaria de la misma precedencia.
#[derive(Default)]
pub struct Infix<'tree> {
    operands: Vec<Node<'tree>>,
    operators: Vec<&'tree str>,
}

pub fn walk_infix<'tree>(
    v: &Visitor<'tree>,
    precedence_level: u8,
    node: Node<'tree>,
    infix: &mut Infix<'tree>,
) {
    let sides = (
        node.child_by_field_name("left"),
        node.child_by_field_name("right"),
    );
    let (Some(left), Some(right)) = sides else {
        infix.operands.push(node);
        return;
    };
    if node.kind() != "binary_expression" || precedence(operator_of(v, node)) != precedence_level {
        infix.operands.push(node);
        return;
    }
    walk_infix(v, precedence_level, left, infix);
    infix.operators.push(operator_of(v, node));
    walk_infix(v, precedence_level, right, infix);
}

// `visitBinary`: los operandos de una cadena del mismo operador (o de la misma precedencia)
// en un solo nivel, cortando antes de cada operador.
pub fn visit_binary<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let mut infix = Infix::default();
    walk_infix(v, precedence(operator_of(v, node)), node, &mut infix);
    let Infix { operands, operators } = infix;
    let fill_mode = if has_only_short_items(v, &operands) {
        FillMode::Independent
    } else {
        FillMode::Unified
    };
    v.builder.open(PLUS_FOUR);
    let (first, rest) = operands.split_first().ok_or_else(|| Visitor::unsupported(node))?;
    v.scan(*first)?;
    for (operator, operand) in operators.iter().zip(rest) {
        v.builder.add_break(BreakOp::filled(fill_mode, " "));
        v.builder.op(operator)?;
        v.builder.space();
        v.scan(*operand)?;
    }
    v.builder.close();
    Ok(())
}

pub fn visit_assignment<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let (Some(left), Some(right)) = (
        node.child_by_field_name("left"),
        node.child_by_field_name("right"),
    ) else {
        return Err(Visitor::unsupported(node));
    };
    v.builder.open(PLUS_FOUR);
    v.scan(left)?;
    v.builder.space();
    v.builder.op(operator_of(v, node))?;
    v.builder.break_op(" ", Indent::ZERO);
    v.scan(right)?;
    v.builder.close();
    Ok(())
}

// `visitUnary`: `-x`, `!x`, `x++`; entre dos signos iguales queda un espacio (`- -x`).
pub fn visit_unary<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let operand = named_children(node)
        .into_iter()
        .last()
        .ok_or_else(|| Visitor::unsupported(node))?;
    let operator_node = node.child(0).ok_or_else(|| Visitor::unsupported(node))?;
    let is_postfix = operator_node.start_byte() >= operand.end_byte() || node.child(0) == Some(operand);
    if is_postfix {
        let operator = node.child(1).map(|child| v.text(child)).unwrap_or_default();
        v.scan(operand)?;
        return v.builder.op(operator).map_err(Into::into);
    }
    let operator = v.text(operator_node);
    v.builder.op(operator)?;
    if ambiguous_unary_operator(v, operator, operand) {
        v.builder.space();
    }
    v.scan(operand)
}

pub fn ambiguous_unary_operator<'tree>(v: &Visitor<'tree>, operator: &str, operand: Node<'tree>) -> bool {
    if operator != "-" && operator != "+" {
        return false;
    }
    let inner_operator = match operand.kind() {
        "unary_expression" => operand.child(0).map(|child| v.text(child)).unwrap_or_default(),
        "update_expression" => {
            let first = operand.child(0);
            if first.is_some_and(|child| child.is_named()) {
                return false;
            }
            first.map(|child| v.text(child)).unwrap_or_default()
        }
        _ => return false,
    };
    inner_operator.starts_with(operator)
}

pub fn visit_ternary<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let (Some(condition), Some(consequence), Some(alternative)) = (
        node.child_by_field_name("condition"),
        node.child_by_field_name("consequence"),
        node.child_by_field_name("alternative"),
    ) else {
        return Err(Visitor::unsupported(node));
    };
    v.builder.open(PLUS_FOUR);
    v.scan(condition)?;
    v.builder.break_op(" ", Indent::ZERO);
    v.token("?")?;
    v.builder.space();
    v.scan(consequence)?;
    v.builder.break_op(" ", Indent::ZERO);
    v.token(":")?;
    v.builder.space();
    v.scan(alternative)?;
    v.builder.close();
    Ok(())
}

pub fn visit_cast<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let mut cursor = node.walk();
    let types: Vec<Node<'tree>> = node.children_by_field_name("type", &mut cursor).collect();
    let value = node
        .child_by_field_name("value")
        .ok_or_else(|| Visitor::unsupported(node))?;
    let [type_node] = types.as_slice() else {
        return Err(Visitor::unsupported(node));
    };
    v.builder.open(PLUS_FOUR);
    v.token("(")?;
    v.scan(*type_node)?;
    v.token(")")?;
    v.builder.break_op(" ", Indent::ZERO);
    v.scan(value)?;
    v.builder.close();
    Ok(())
}

pub fn visit_parenthesized<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    let expression = named_children(node)
        .first()
        .copied()
        .ok_or_else(|| Visitor::unsupported(node))?;
    v.token("(")?;
    v.scan(expression)?;
    v.token(")")
}

pub fn visit_instanceof<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let left = node
        .child_by_field_name("left")
        .ok_or_else(|| Visitor::unsupported(node))?;
    let right = node.child_by_field_name("right");
    let pattern = node.child_by_field_name("pattern");
    if pattern.is_some() || node.child_by_field_name("name").is_some() {
        return Err(Visitor::unsupported(node));
    }
    let right = right.ok_or_else(|| Visitor::unsupported(node))?;
    v.builder.open(PLUS_FOUR);
    v.scan(left)?;
    v.builder.break_op(" ", Indent::ZERO);
    v.builder.open(ZERO);
    v.token("instanceof")?;
    v.builder.break_op(" ", Indent::ZERO);
    v.scan(right)?;
    v.builder.close();
    v.builder.close();
    Ok(())
}

pub fn visit_method_invocation<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    if handle_log_statement(v, node)? {
        return Ok(());
    }
    visit_dot(v, node)
}

// `this(...)` o `super(...)` al principio de un constructor: javac lo lee como una llamada.
pub fn visit_explicit_constructor_invocation<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    if node.child_by_field_name("object").is_some() || node.child_by_field_name("type_arguments").is_some() {
        return Err(Visitor::unsupported(node));
    }
    let constructor = node
        .child_by_field_name("constructor")
        .ok_or_else(|| Visitor::unsupported(node))?;
    let arguments = node
        .child_by_field_name("arguments")
        .map(named_children)
        .unwrap_or_default();
    let type_arguments_tag = new_tag();
    v.builder.open(PLUS_FOUR);
    v.token(v.text(constructor))?;
    v.builder
        .open(Indent::conditional(&type_arguments_tag, PLUS_FOUR, ZERO));
    add_arguments(v, &arguments, ZERO)?;
    v.builder.close();
    v.builder.close();
    v.token(";")
}

// `visitNewClass`: `new Tipo<>(args)`, con cuerpo si es anónima.
pub fn visit_object_creation<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let children = named_children(node);
    let type_node = node
        .child_by_field_name("type")
        .ok_or_else(|| Visitor::unsupported(node))?;
    let arguments = node
        .child_by_field_name("arguments")
        .map(named_children)
        .unwrap_or_default();
    let body = children
        .iter()
        .copied()
        .find(|child| child.kind() == "class_body");
    let enclosing = children.first().copied().filter(|first| {
        first.end_byte() <= type_node.start_byte()
            && first.kind() != "type_arguments"
            && !super::types::is_annotation(*first)
    });
    let type_arguments = children
        .iter()
        .copied()
        .find(|child| child.kind() == "type_arguments" && child.end_byte() <= type_node.start_byte());
    v.builder.open(ZERO);
    if let Some(enclosing) = enclosing {
        v.scan(enclosing)?;
        v.builder.break_op("", Indent::ZERO);
        v.token(".")?;
    }
    v.token("new")?;
    v.builder.space();
    add_type_arguments(v, type_arguments, PLUS_FOUR)?;
    v.scan(type_node)?;
    add_arguments(v, &arguments, PLUS_FOUR)?;
    v.builder.close();
    if let Some(body) = body {
        add_body_declarations(v, &named_children(body))?;
    }
    Ok(())
}
