use crate::formatter::python::ast::{Expr, NodeId};
use crate::formatter::python::context::Formatter;

pub fn left_most(f: &Formatter<'_>, expression: NodeId) -> NodeId {
    let mut current = expression;
    while let Some(left) = left_child(f, current) {
        if f.is_expression_parenthesized(left) {
            break;
        }
        current = left;
    }
    current
}

fn left_child(f: &Formatter<'_>, expression: NodeId) -> Option<NodeId> {
    let node = f.ast.expr(expression)?;
    if let Expr::BinOp { left, .. }
    | Expr::Compare { left, .. }
    | Expr::IfExp { body: left, .. }
    | Expr::Call { func: left, .. }
    | Expr::Attribute { value: left, .. }
    | Expr::Subscript { value: left, .. } = node
    {
        return Some(*left);
    }
    if let Expr::BoolOp { values, .. } = node {
        return values.first().copied();
    }
    if let Expr::Generator {
        elt,
        parenthesized: false,
        ..
    } = node
    {
        return Some(*elt);
    }
    if let Expr::Tuple {
        elts,
        parenthesized: false,
    } = node
    {
        return elts.first().copied();
    }
    if let Expr::Slice { lower, .. } = node {
        return *lower;
    }
    None
}
