use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use super::java::text;
use super::java_called_receivers::receiver_facts;
use super::java_null_checks::{
    checked_expression, dereferenced_local, getter_local, is_stable_call, is_stable_getter,
};
use super::java_null_inference::{CallTarget, NullArgument, call_target};
use super::java_null_origin::ArgumentShape;
use super::java_receivers::{StaticImports, Variables};
use crate::lint::java::call_arguments;
use crate::syntax::fields::{LEFT_FIELD, OBJECT_FIELD};
use crate::syntax::one_based;

const INVOCATION: &str = "method_invocation";
const IDENTIFIER: &str = "identifier";
const LAMBDA: &str = "lambda_expression";
const QUALIFIER_SEPARATOR: char = '.';
const ASSIGNMENT: &str = "assignment_expression";

// Lo que se sabe del archivo hasta el punto que se recorre: lo que ya se chequeó contra null (por
// texto), las llamadas pasadas como argumento (por texto, con dónde termina la llamada que las
// recibe) y las llamadas que ya son parte de una cadena.
#[derive(Default)]
pub struct NullFacts {
    known: Known,
    pub(super) seen: HashSet<usize>,
    lambdas: Vec<(usize, Known)>,
}

#[derive(Default, Clone)]
struct Known {
    checked: HashSet<String>,
    passed: HashMap<String, Vec<(usize, NullArgument)>>,
    getter_locals: HashMap<String, String>,
    dereferenced: HashSet<String>,
}

impl NullFacts {
    // Un chequeo vale dentro del método donde está: al entrar en otro se olvida.
    pub fn enter_method(&mut self) {
        self.known = Known::default();
        self.lambdas.clear();
    }

    pub(super) fn remember_checked(&mut self, invocation: Node<'_>, source: &[u8]) {
        self.known.checked.insert(compact(text(invocation, source)));
    }

    // Una lambda arranca sólo con lo que se sabía de las variables locales donde se escribe: como
    // `createClosureState` de IntelliJ, olvida campos y llamadas, que pueden cambiar antes de que
    // corra. Lo que se aprende adentro no sale, y la de al lado no lo ve.
    fn track_lambdas(&mut self, node: Node<'_>) {
        while let Some((_, outer)) = self.lambdas.pop_if(|(end, _)| *end <= node.start_byte()) {
            self.known = outer;
        }
        if node.kind() == LAMBDA {
            let closure = Known {
                checked: self
                    .known
                    .checked
                    .iter()
                    .filter(|written| is_plain_variable(written))
                    .cloned()
                    .collect(),
                ..Known::default()
            };
            self.lambdas
                .push((node.end_byte(), std::mem::replace(&mut self.known, closure)));
        }
    }

    // Se llama en orden de recorrido: un chequeo cuenta para lo que viene después.
    pub fn observe(&mut self, node: Node<'_>, source: &[u8], context: (&Variables, &StaticImports)) {
        let (variables, imported) = context;
        self.track_lambdas(node);
        self.forget_reassigned(node, source);
        if let Some(checked) = checked_expression(node, source) {
            let is_plain_call =
                checked.kind() == INVOCATION && is_stable_call(checked) && !is_stable_getter(checked, source);
            let remembered = if is_plain_call {
                &mut self.known.dereferenced
            } else {
                &mut self.known.checked
            };
            remembered.insert(compact(text(checked, source)));
        }
        if let Some((local, getter)) = getter_local(node, source) {
            self.known.getter_locals.insert(local, compact(&getter));
        }
        if let Some(getter) =
            dereferenced_local(node, source).and_then(|local| self.known.getter_locals.get(local))
        {
            self.known.checked.insert(getter.clone());
        }
        let arguments = call_arguments(node);
        if !arguments.iter().any(|argument| argument.kind() == INVOCATION) {
            return;
        }
        let Some(CallTarget {
            name,
            is_constructor,
            receiver,
        }) = call_target(node, source, imported, variables)
        else {
            return;
        };
        let receiver_arguments = receiver_facts(node, source, imported, variables);
        for (index, argument) in arguments.iter().enumerate() {
            if argument.kind() != INVOCATION {
                continue;
            }
            let start = argument.start_position();
            let used = NullArgument {
                name: name.clone(),
                is_constructor,
                arity: arguments.len(),
                receiver: receiver.clone(),
                index,
                line: one_based(start.row),
                column: one_based(start.column),
                cast: None,
                shape: ArgumentShape::MaybeArray,
                receiver_arguments: receiver_arguments.clone(),
            };
            self.known
                .passed
                .entry(compact(text(*argument, source)))
                .or_default()
                .push((node.end_byte(), used));
        }
    }

    // Un getter ya desreferenciado no vuelve a dar null en el mismo método: IntelliJ sigue la
    // llamada sin argumentos como si fuera un campo, mientras el receptor sea el mismo objeto.
    pub(super) fn remember_dereferenced(&mut self, invocation: Node<'_>, source: &[u8]) {
        let mut current = invocation;
        while let Some(object) = current.child_by_field_name(OBJECT_FIELD)
            && object.kind() == INVOCATION
        {
            if is_stable_getter(object, source) {
                self.known.checked.insert(compact(text(object, source)));
            } else if is_stable_call(object) {
                self.known.dereferenced.insert(compact(text(object, source)));
            }
            current = object;
        }
    }

    // Asignar una variable borra lo que se sabía de ella y de las llamadas sobre ella.
    fn forget_reassigned(&mut self, node: Node<'_>, source: &[u8]) {
        let Some(variable) = node
            .child_by_field_name(LEFT_FIELD)
            .filter(|left| node.kind() == ASSIGNMENT && left.kind() == IDENTIFIER)
        else {
            return;
        };
        let name = text(variable, source);
        self.known.getter_locals.remove(name);
        let member_prefix = format!("{name}{QUALIFIER_SEPARATOR}");
        let unrelated = |known: &String| known != name && !known.starts_with(&member_prefix);
        self.known.checked.retain(unrelated);
        self.known.dereferenced.retain(unrelated);
    }

    // Una llamada sin argumentos que no es un getter, ya desreferenciada: el índice decide si el método
    // es puro (entonces IntelliJ también la recuerda: `domain.publicSuffix()`).
    pub(super) fn was_dereferenced(&self, expression: Node<'_>, source: &[u8]) -> bool {
        self.known
            .dereferenced
            .contains(&compact(text(expression, source)))
    }

    pub(super) fn is_checked(&self, expression: Node<'_>, source: &[u8]) -> bool {
        self.known.checked.contains(&compact(text(expression, source)))
    }

    // La llamada que recibe la expresión como uno de sus argumentos, si la recibe así.
    pub(super) fn passed_as(&self, expression: Node<'_>, source: &[u8]) -> Option<Box<NullArgument>> {
        let start = expression.start_position();
        self.known
            .passed
            .get(&compact(text(expression, source)))?
            .iter()
            .map(|(_, used)| used)
            .find(|used| used.line == one_based(start.row) && used.column == one_based(start.column))
            .map(|used| Box::new(used.clone()))
    }

    pub(super) fn passed_before(&self, expression: Node<'_>, source: &[u8]) -> Vec<NullArgument> {
        self.known
            .passed
            .get(&compact(text(expression, source)))
            .into_iter()
            .flatten()
            .filter(|(call_end, _)| *call_end <= expression.start_byte())
            .map(|(_, used)| used.clone())
            .collect()
    }
}

fn is_plain_variable(written: &str) -> bool {
    written
        .chars()
        .all(|letter| letter.is_alphanumeric() || letter == '_' || letter == '$')
}

fn compact(written: &str) -> String {
    written.split_whitespace().collect()
}
