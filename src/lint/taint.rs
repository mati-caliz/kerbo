pub mod aliases;
pub mod closures;
pub mod collections;
pub mod commands;
pub mod evaluator;
pub mod folding;
pub mod responses;
mod values;

pub use values::{Atom, Dangers, Flow, Literal, State, Value, element, join_states};

use super::java_receivers::Receiver;
use crate::language::Language;
use crate::syntax::one_based;
use tree_sitter::Node;

// Los lenguajes cuyos archivos se cruzan entre sí: los de uno sólo se llaman entre ellos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaintFamily {
    Python,
    Ecmascript,
    Go,
}

impl TaintFamily {
    pub const fn of(language: Language) -> Option<Self> {
        match language {
            Language::Python => Some(Self::Python),
            Language::JavaScript | Language::TypeScript | Language::Tsx => Some(Self::Ecmascript),
            Language::Go => Some(Self::Go),
            Language::Java
            | Language::Rust
            | Language::Sql
            | Language::Dockerfile
            | Language::Compose
            | Language::Shell
            | Language::Rails => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SinkKind {
    Sql,
    Command,
    Path,
    Html,
}

impl SinkKind {
    pub const ALL: [Self; 4] = [Self::Sql, Self::Command, Self::Path, Self::Html];
    pub const ALL_BITS: u8 = 0b1111;

    pub const fn index(self) -> usize {
        match self {
            Self::Sql => 0,
            Self::Command => 1,
            Self::Path => 2,
            Self::Html => 3,
        }
    }

    pub const fn bit(self) -> u8 {
        match self {
            Self::Sql => 0b0001,
            Self::Command => 0b0010,
            Self::Path => 0b0100,
            Self::Html => 0b1000,
        }
    }
}

// Sobre qué se llama un posible sumidero: un tipo conocido, un campo estático de otra clase (cuyo
// tipo sabe el índice), un constructor, o un sumidero que el archivo ya reconoce.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SinkReceiver {
    Type(String),
    StaticField { owner: String, field: String },
    Constructor(String),
    Known(SinkKind),
}

// Una llamada que puede recibir una consulta, un comando o una ruta, con lo que lleva cada argumento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaintSink {
    pub callee: String,
    pub receiver: SinkReceiver,
    pub arguments: Vec<Flow>,
    pub line: usize,
    pub column: usize,
}

// Una llamada cuyo resultado decide el índice: a un método del proyecto, lo que devuelve él; si
// no, lo que traen el receptor y los argumentos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaintCall {
    pub name: String,
    pub receiver: Receiver,
    pub receiver_flow: Flow,
    pub arguments: Vec<Flow>,
}

// Lo que un método hace con los datos: qué devuelve, qué llama y qué llega a cada sumidero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaintMethod {
    pub name: String,
    pub owner: String,
    pub arity: usize,
    pub returns: Flow,
    pub calls: Vec<TaintCall>,
    pub sinks: Vec<TaintSink>,
}

// Un sumidero de tipo conocido, en la posición del nodo.
pub fn sink_at(node: Node<'_>, callee: &str, kind: SinkKind, arguments: Vec<Flow>) -> TaintSink {
    let start = node.start_position();
    TaintSink {
        callee: callee.to_owned(),
        receiver: SinkReceiver::Known(kind),
        arguments,
        line: one_based(start.row),
        column: one_based(start.column),
    }
}

// Anota la llamada para cruzarla después con el método llamado: vale lo que él devuelva.
pub fn recorded_call(calls: &mut Vec<TaintCall>, call: TaintCall) -> Value {
    calls.push(call);
    Value::Data(Flow::of(Atom::Call(calls.len().saturating_sub(1))))
}

// Una llamada que no es fuente ni sumidero, con lo que hace falta para saber qué devuelve:
// `object` es la variable sobre la que se llama, si es una.
pub struct ReturnedCall<'call> {
    pub qualified: Option<&'call str>,
    pub method: &'call str,
    pub object: Option<&'call str>,
    pub receiver_flow: Flow,
    pub carried: Vec<Flow>,
}

// Las tablas de un lenguaje para las llamadas: qué escapa cada función, qué métodos devuelven algo
// limpio y cuáles guardan sus argumentos en el receptor.
pub struct CallTables {
    pub escapes: fn(&str) -> Option<SinkKind>,
    pub gives_clean_result: fn(&str) -> bool,
    pub absorbing: &'static [&'static str],
}

// Lo que devuelve la llamada: escapado, limpio, guardado en el receptor o lo que decida el índice
// cuando se crucen los métodos del proyecto.
pub fn returned_value(
    calls: &mut Vec<TaintCall>,
    state: &mut State,
    call: ReturnedCall<'_>,
    tables: &CallTables,
) -> Value {
    if let Some(kind) = call.qualified.and_then(tables.escapes) {
        return escaped(&call.carried, kind);
    }
    if (tables.gives_clean_result)(call.method) {
        return Value::clean();
    }
    if tables.absorbing.contains(&call.method)
        && let Some(receiver) = call.object
    {
        absorb(state, receiver.to_owned(), call.receiver_flow, &call.carried);
        return Value::clean();
    }
    recorded_call(
        calls,
        TaintCall {
            name: call.method.to_owned(),
            receiver: call.qualified.map_or(Receiver::Unknown, |qualified| {
                Receiver::Type(qualified.to_owned())
            }),
            receiver_flow: call.receiver_flow,
            arguments: call.carried,
        },
    )
}

// Lo que llevan los argumentos de un escape, sin el peligro que neutraliza.
pub fn escaped(carried: &[Flow], kind: SinkKind) -> Value {
    Value::Data(
        carried
            .iter()
            .fold(Flow::default(), Flow::union)
            .without(kind.bit()),
    )
}

// Un método que guarda sus argumentos en el receptor (`lista.append(x)`): la variable pasa a
// llevar lo que tenía más lo que recibió.
pub fn absorb(state: &mut State, receiver: String, receiver_flow: Flow, carried: &[Flow]) {
    state.insert(
        receiver,
        Value::Data(carried.iter().fold(receiver_flow, Flow::union)),
    );
}

// Para qué sumideros deja de ser peligroso lo que devuelve la función `qualified`: HTML si su
// nombre simple (lo que sigue al último de `boundaries`) habla de escapar HTML, o lo que diga
// la lista en la que aparece.
pub fn escape_kind(qualified: &str, boundaries: &[char], lists: &[(&[&str], SinkKind)]) -> Option<SinkKind> {
    let simple = qualified.rsplit(boundaries).next().unwrap_or(qualified);
    if responses::is_named_html_escape(simple) {
        return Some(SinkKind::Html);
    }
    kind_listed(qualified, lists)
}

// El tipo de sumidero (o de escape) de un nombre según las listas de cada tipo, en orden.
pub fn kind_listed(written: &str, lists: &[(&[&str], SinkKind)]) -> Option<SinkKind> {
    lists
        .iter()
        .find(|(names, _)| names.contains(&written))
        .map(|(_, kind)| *kind)
}
