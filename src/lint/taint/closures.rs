use super::evaluator::Evaluator;
use super::values::{State, join_states};
use super::{SinkKind, SinkReceiver, TaintSink};
use tree_sitter::Node;

// Lo que ve una función escrita dentro de otra: las variables de afuera y sus parámetros encima.
pub fn closure_scope(outer: &State, parameters: &State) -> State {
    let mut inner = outer.clone();
    inner.extend(
        parameters
            .iter()
            .map(|(name, value)| (name.clone(), value.clone())),
    );
    inner
}

// Lo que la función les asignó a las variables de afuera puede haber pasado o no: se suma a lo
// que tenían. Sus parámetros no salen de ella.
pub fn merge_closure_assignments(state: &mut State, after: Option<State>, parameters: &State) {
    for (name, value) in after.into_iter().flatten() {
        if parameters.contains_key(&name) {
            continue;
        }
        if let Some(existing) = state.remove(&name) {
            state.insert(name, existing.join(value));
        }
    }
}

// Con una respuesta de texto plano, el HTML que escribió el código desde `first` no es peligro;
// `keep` dice cuáles se quedan igual.
pub fn drop_html_sinks_from(sinks: &mut Vec<TaintSink>, first: usize, keep: impl Fn(&TaintSink) -> bool) {
    let mut position = 0;
    sinks.retain(|sink| {
        position += 1;
        position <= first || !matches!(sink.receiver, SinkReceiver::Known(SinkKind::Html)) || keep(sink)
    });
}

// Un `break` o un `continue`: lo que se sabe en ese punto sale por la salida del bucle que lo
// encierra, y después de él no sigue nada.
pub fn leave_loop(exits: &mut [Option<State>], state: State) -> Option<State> {
    if let Some(exit) = exits.last_mut() {
        *exit = join_states(exit.take(), Some(state));
    }
    None
}

// Las vueltas que se le da a un bucle: con dos, lo que asigna una vuelta llega a la siguiente.
const LOOP_PASSES: usize = 2;

// Un bucle: en cada vuelta se evalúa la condición, si tiene, y `pass` corre el cuerpo sobre lo que
// se sabe al entrar; lo de cada vuelta se suma a la entrada. Devuelve lo que se sabe al terminar las vueltas y lo que salió por un `break`.
pub fn repeat_loop<'source, I: Evaluator<'source>>(
    interpreter: &mut I,
    state: State,
    condition: Option<Node<'_>>,
    mut pass: impl FnMut(&mut I, State) -> Option<State>,
) -> (Option<State>, Option<State>) {
    interpreter.exits().push(None);
    let mut entry = Some(state);
    for _ in 0..LOOP_PASSES {
        let Some(mut current) = entry.clone() else {
            break;
        };
        if let Some(test) = condition {
            interpreter.expression(test, &mut current);
        }
        let after = pass(interpreter, current);
        entry = join_states(entry, after);
    }
    let broken = interpreter.exits().pop().flatten();
    (entry, broken)
}

// Las partes de un `try`: el cuerpo, el bloque de cada manejador de excepciones, el `else` que corre
// si no hubo ninguna y el `finally`.
#[derive(Default)]
pub struct TryParts<'tree> {
    pub body: Option<Node<'tree>>,
    pub handlers: Vec<Node<'tree>>,
    pub otherwise: Option<Node<'tree>>,
    pub finally: Option<Node<'tree>>,
}

// Un `try`: el cuerpo corre sobre la entrada; cada manejador, sobre la entrada o lo que dejó el
// cuerpo (la excepción pudo saltar en cualquier punto); el `else`, sobre lo que dejó el cuerpo. El
// `finally` arranca también con lo que había a la entrada. `statement` corre una sentencia.
pub fn try_flow<I>(
    interpreter: &mut I,
    state: State,
    parts: TryParts<'_>,
    statement: fn(&mut I, Node<'_>, State) -> Option<State>,
) -> Option<State> {
    let mut result = parts
        .body
        .and_then(|body| statement(interpreter, body, state.clone()));
    for handler in parts.handlers {
        let handled = join_states(Some(state.clone()), result.clone())
            .and_then(|entry| statement(interpreter, handler, entry));
        result = join_states(result, handled);
    }
    if let Some(otherwise) = parts.otherwise {
        result = result.and_then(|current| statement(interpreter, otherwise, current));
    }
    let Some(block) = parts.finally else {
        return result;
    };
    let entry = join_states(Some(state), result.clone()).unwrap_or_default();
    statement(interpreter, block, entry).and(result)
}
