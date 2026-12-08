use tree_sitter::Node;

use super::statements::Interpreter;
use crate::lint::taint::evaluator::{Evaluator, constant_operation};
use crate::lint::taint::folding::{fold_binary, truth};
use crate::lint::taint::{Literal, State, Value};
use crate::syntax::fields::OPERATORS_FIELD;
use crate::syntax::named_children;

const PLUS: &str = "+";
const PERCENT: &str = "%";
const SLASH: &str = "/";
const IN: &str = "in";
const NOT_IN: &str = "not in";
const AND: &str = "and";
const OR: &str = "or";
const BOTH: &str = "&&";
const EITHER: &str = "||";

pub(super) fn binary(interpreter: &mut Interpreter<'_, '_>, node: Node<'_>, state: &mut State) -> Value {
    let (left, right, operator) = interpreter.binary_parts(node, state);
    if let Some(folded) = constant_operation(operator, &left, &right) {
        return folded;
    }
    if operator == PLUS || operator == PERCENT || operator == SLASH {
        Value::Data(left.flow().union(&right.flow()))
    } else {
        Value::clean()
    }
}

// `a or b` devuelve uno de los dos, no un booleano: lleva lo de ambos.
pub(super) fn boolean(interpreter: &mut Interpreter<'_, '_>, node: Node<'_>, state: &mut State) -> Value {
    let (left, right, written) = interpreter.binary_parts(node, state);
    let operator = match written {
        AND => BOTH,
        OR => EITHER,
        _ => return Value::Data(left.flow().union(&right.flow())),
    };
    match (left.literal(), right.literal()) {
        (Some(Literal::Boolean(one)), Some(Literal::Boolean(two))) => {
            fold_binary(operator, &Literal::Boolean(*one), &Literal::Boolean(*two))
                .map_or_else(Value::clean, Value::Constant)
        }
        _ => Value::Data(left.flow().union(&right.flow())),
    }
}

pub(super) fn comparison(interpreter: &mut Interpreter<'_, '_>, node: Node<'_>, state: &mut State) -> Value {
    let operands: Vec<Value> = named_children(node)
        .into_iter()
        .map(|operand| interpreter.expression(operand, state))
        .collect();
    let mut cursor = node.walk();
    let operators: Vec<&str> = node
        .children_by_field_name(OPERATORS_FIELD, &mut cursor)
        .map(|operator| interpreter.text(operator))
        .collect();
    let ([one, two], [operator]) = (operands.as_slice(), operators.as_slice()) else {
        return Value::clean();
    };
    let (Some(left), Some(right)) = (one.literal(), two.literal()) else {
        return Value::clean();
    };
    let contained = |needle: &Literal, haystack: &Literal| match (needle, haystack) {
        (Literal::Text(small), Literal::Text(big)) => Some(big.contains(small.as_str())),
        _ => None,
    };
    let decided = match *operator {
        IN => contained(left, right),
        NOT_IN => contained(left, right).map(|found| !found),
        other => truth(fold_binary(other, left, right).as_ref()),
    };
    decided.map_or_else(Value::clean, |flag| Value::Constant(Literal::Boolean(flag)))
}

pub(super) fn conditional(interpreter: &mut Interpreter<'_, '_>, node: Node<'_>, state: &mut State) -> Value {
    let parts = named_children(node);
    let [taken, condition, other] = parts.as_slice() else {
        return Value::clean();
    };
    let decided = truth(interpreter.expression(*condition, state).literal());
    match decided {
        Some(true) => interpreter.expression(*taken, state),
        Some(false) => interpreter.expression(*other, state),
        None => {
            let first = interpreter.expression(*taken, state);
            first.join(interpreter.expression(*other, state))
        }
    }
}
