use tree_sitter::Node;

use super::folding::{fold_binary, fold_unary, truth};
use super::values::{Flow, Literal, State, Value, element};
use crate::syntax::fields::{
    ALTERNATIVE_FIELD, CONDITION_FIELD, CONSEQUENCE_FIELD, LEFT_FIELD, OPERATOR_FIELD, RIGHT_FIELD,
};
use crate::syntax::named_children;

const DIGIT_SEPARATOR: char = '_';
const IDENTIFIER: &str = "identifier";
const TRUE: &str = "true";
const FALSE: &str = "false";

// Un entero como se escribe en el código, con o sin separadores (`1_000`).
pub fn integer_literal(written: &str) -> Option<Literal> {
    written
        .replace(DIGIT_SEPARATOR, "")
        .parse()
        .ok()
        .map(Literal::Integer)
}

// `true` o `false`, que se escriben igual en todos los lenguajes que siguen constantes.
pub fn boolean_literal(kind: &str) -> Option<Literal> {
    match kind {
        TRUE => Some(Literal::Boolean(true)),
        FALSE => Some(Literal::Boolean(false)),
        _ => None,
    }
}

// Para el lenguaje que no sigue constantes escritas.
pub const fn no_literal(_node: Node<'_>, _source: &[u8]) -> Option<Literal> {
    None
}

// Los dos lados de una asignación o de una operación binaria, si están los dos.
pub fn left_and_right(node: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    node.child_by_field_name(LEFT_FIELD)
        .zip(node.child_by_field_name(RIGHT_FIELD))
}

// El resultado de una operación entre dos constantes, si se puede calcular.
pub fn constant_operation(operator: &str, left: &Value, right: &Value) -> Option<Value> {
    left.literal()
        .zip(right.literal())
        .and_then(|(one, two)| fold_binary(operator, one, two))
        .map(Value::Constant)
}

// Lo que comparten los intérpretes de todos los lenguajes: cada uno dice cómo evalúa un nodo y
// cómo lee su texto, y de eso salen los casos que se escriben igual en todos.
pub trait Evaluator<'source> {
    fn source(&self) -> &'source [u8];

    // Lo que salió por un `break` de cada bucle abierto, del más externo al más interno.
    fn exits(&mut self) -> &mut Vec<Option<State>>;

    // Lo que es una constante escrita en el código.
    fn literal(&self, node: Node<'_>) -> Option<Literal>;

    // Todo lo que no es una constante: cada lenguaje sabe qué hace cada clase de nodo.
    fn compound(&mut self, node: Node<'_>, state: &mut State) -> Value;

    fn expression(&mut self, node: Node<'_>, state: &mut State) -> Value {
        if let Some(literal) = self.literal(node) {
            return Value::Constant(literal);
        }
        if node.kind() == IDENTIFIER {
            return self.variable(node, state);
        }
        self.compound(node, state)
    }

    // Un string con huecos (`${x}`, `{x}`): constante si no tiene ninguno; si no, lo que traen los
    // huecos. `kinds` son la clase del texto escrito y la del hueco.
    fn interpolated(&mut self, node: Node<'_>, kinds: (&str, &str), state: &mut State) -> Value {
        let (written_kind, hole_kind) = kinds;
        let parts = named_children(node);
        if parts.iter().all(|part| part.kind() != hole_kind) {
            let written: String = parts
                .iter()
                .filter(|part| part.kind() == written_kind)
                .map(|part| self.text(*part))
                .collect();
            return Value::Constant(Literal::Text(written));
        }
        Value::Data(
            parts
                .into_iter()
                .filter(|part| part.kind() == hole_kind)
                .flat_map(named_children)
                .fold(Flow::default(), |flow, inner| {
                    flow.union(&self.expression(inner, state).flow())
                }),
        )
    }

    // El lado izquierdo de una asignación y lo que vale el derecho.
    fn assigned<'tree>(&mut self, node: Node<'tree>, state: &mut State) -> Option<(Node<'tree>, Value)> {
        let (left, right) = left_and_right(node)?;
        Some((left, self.expression(right, state)))
    }

    // `for x in xs`: liga el destino con `bind` a lo que traen los elementos.
    fn bind_iteration(
        &mut self,
        node: Node<'_>,
        state: &mut State,
        bind: fn(&mut Self, Node<'_>, &Value, &mut State),
    ) where
        Self: Sized,
    {
        if let Some((target, iterable)) = left_and_right(node) {
            let items = self.expression(iterable, state).flow();
            bind(self, target, &Value::Data(items), state);
        }
    }

    fn text(&self, node: Node<'_>) -> &'source str {
        node.utf8_text(self.source()).unwrap_or_default()
    }

    fn variable(&self, node: Node<'_>, state: &State) -> Value {
        state.get(self.text(node)).cloned().unwrap_or_else(Value::clean)
    }

    fn field_value(&mut self, node: Node<'_>, field: &str, state: &mut State) -> Value {
        node.child_by_field_name(field)
            .map_or_else(Value::clean, |inner| self.expression(inner, state))
    }

    fn operator_of(&self, node: Node<'_>) -> &'source str {
        node.child_by_field_name(OPERATOR_FIELD)
            .map(|written| self.text(written))
            .unwrap_or_default()
    }

    // `-x`, `!x`: se calcula si el operando es una constante; si no, no lleva nada.
    fn folded_unary(&mut self, node: Node<'_>, operand_field: &str, state: &mut State) -> Value {
        let operand = self.field_value(node, operand_field, state);
        operand
            .literal()
            .and_then(|literal| fold_unary(self.operator_of(node), literal))
            .map_or_else(Value::clean, Value::Constant)
    }

    // `c ? a : b`: si la condición es constante, sólo la rama que se toma; si no, las dos.
    fn ternary(&mut self, node: Node<'_>, state: &mut State) -> Value {
        let condition = self.field_value(node, CONDITION_FIELD, state);
        match truth(condition.literal()) {
            Some(true) => self.field_value(node, CONSEQUENCE_FIELD, state),
            Some(false) => self.field_value(node, ALTERNATIVE_FIELD, state),
            None => {
                let taken = self.field_value(node, CONSEQUENCE_FIELD, state);
                taken.join(self.field_value(node, ALTERNATIVE_FIELD, state))
            }
        }
    }

    // `colección[índice]`: lo que hay en esa posición, o todo lo que lleva la colección.
    fn element_at(&mut self, node: Node<'_>, fields: (&str, &str), state: &mut State) -> Value {
        let collection = self.field_value(node, fields.0, state);
        let index = self.field_value(node, fields.1, state);
        element(&collection, &index)
    }

    // Los dos lados de una operación binaria, ya evaluados.
    fn operands(&mut self, node: Node<'_>, state: &mut State) -> (Value, Value) {
        let left = self.field_value(node, LEFT_FIELD, state);
        let right = self.field_value(node, RIGHT_FIELD, state);
        (left, right)
    }

    // Evalúa los hijos por lo que hacen (llamadas, asignaciones), sin quedarse con su valor.
    fn evaluate_children(&mut self, node: Node<'_>, state: &mut State) {
        for child in named_children(node) {
            self.expression(child, state);
        }
    }

    // Los dos lados ya evaluados y el operador.
    fn binary_parts(&mut self, node: Node<'_>, state: &mut State) -> (Value, Value, &'source str) {
        let (left, right) = self.operands(node, state);
        (left, right, self.operator_of(node))
    }

    // Una operación binaria: entre constantes da su resultado; si no, sólo los operadores de
    // `carrying` (los que concatenan) llevan los datos de los dos lados.
    fn carrying_binary(&mut self, node: Node<'_>, state: &mut State, carrying: &[&str]) -> Value {
        let (left, right, operator) = self.binary_parts(node, state);
        if let Some(folded) = constant_operation(operator, &left, &right) {
            return folded;
        }
        if carrying.contains(&operator) {
            Value::Data(left.flow().union(&right.flow()))
        } else {
            Value::clean()
        }
    }

    // Lo que llevan todos los hijos juntos: para lo que no se sabe interpretar mejor.
    fn children_flow(&mut self, node: Node<'_>, state: &mut State) -> Value {
        Value::Data(
            named_children(node)
                .into_iter()
                .fold(Flow::default(), |flow, child| {
                    flow.union(&self.expression(child, state).flow())
                }),
        )
    }
}

// El `Evaluator` del intérprete de un lenguaje: `literal` lee las constantes escritas (`no_literal`
// si no sigue ninguna) y el bloque resuelve, con el intérprete, el nodo y el estado, todo lo que no es una
// constante ni un nombre.
macro_rules! interpreter_evaluator {
    ($literal:path, |$this:ident, $node:ident, $state:ident| $compound:block) => {
        impl<'source> $crate::lint::taint::evaluator::Evaluator<'source> for Interpreter<'source, '_> {
            fn source(&self) -> &'source [u8] {
                self.source
            }

            fn exits(&mut self) -> &mut Vec<Option<$crate::lint::taint::State>> {
                &mut self.exits
            }

            fn literal(&self, node: tree_sitter::Node<'_>) -> Option<$crate::lint::taint::Literal> {
                $literal(node, self.source)
            }

            fn compound(
                &mut $this,
                $node: tree_sitter::Node<'_>,
                $state: &mut $crate::lint::taint::State,
            ) -> $crate::lint::taint::Value $compound
        }
    };
}

pub(crate) use interpreter_evaluator;
