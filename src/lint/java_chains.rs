use tree_sitter::Node;

use super::java::{NAME_FIELD, text};
pub(super) use super::java_chain_uses::argument_count;
use super::java_chain_uses::{
    CLASS_LITERAL, argument_roots, argument_types, arguments_of_kind, field_read_at, guarded_by_non_empty,
    nullable_root_arguments, receiver_root, text_arguments, used_by_parent_at,
};
use super::java_exact_roots::{ExactRoot, exact_root};
use super::java_null_checks::is_stable_getter;
use super::java_null_facts::NullFacts;
use super::java_null_inference::NullArgument;
use super::java_null_origin::{NullOrigin, NullReturn};
use super::java_null_returns::returned_by_method;
use super::java_receivers::{Variables, enclosing_types};
use super::java_throws::ArgumentKind;
use super::java_unboxing::unboxed_at;
use crate::syntax::fields::OBJECT_FIELD;
use crate::syntax::one_based;

const INVOCATION: &str = "method_invocation";
const FIELD_ACCESS: &str = "field_access";
const THIS: &str = "this";
const QUALIFIER_SEPARATOR: char = '.';
const NULL: &str = "null_literal";
const STRING_LITERAL: &str = "string_literal";
const STANDARD_CHARSETS: &str = "StandardCharsets";
const CHARSET_TYPE: &str = "Charset";
const CHARSET_FACTORIES: &[&str] = &["defaultCharset", "forName"];

// De dónde sale el primer objeto de una cadena: una variable con su tipo declarado, o una clase
// cuyo método estático se llama.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChainRoot {
    Instance(String),
    Class(String),
    Member {
        owners: Vec<String>,
        fields: Vec<String>,
    },
    // Una variable `var`: su tipo es lo que devuelve la cadena que la inicializa.
    Returned(Box<Chain>),
    // El parámetro sin tipo de una lambda: el de la interfaz funcional que recibe esa llamada.
    LambdaParameter {
        slot: Box<NullArgument>,
        position: usize,
    },
    // Los campos leídos desde otra raíz (`r.jenkins` con `r` parámetro de una lambda).
    Field {
        of: Box<Self>,
        fields: Vec<String>,
    },
}

// Un paso de una cadena de llamadas: el método, la cantidad de argumentos, dónde está su nombre,
// si su resultado ya se chequeó contra null antes en el archivo y a qué llamadas se pasó antes la
// misma expresión (si alguna exige un parámetro no nulo, IntelliJ la da por no nula después).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainStep {
    pub name: String,
    pub arity: usize,
    pub line: usize,
    pub column: usize,
    pub checked: bool,
    pub class_arguments: Vec<usize>,
    pub null_arguments: Vec<usize>,
    pub text_arguments: Vec<String>,
    pub argument_types: Vec<Option<String>>,
    pub argument_roots: Vec<(usize, ChainRoot)>,
    pub passed_before: Vec<NullArgument>,
    pub dereferenced: bool,
}

// `respuesta.getBody().error()`: la raíz y los pasos en orden. Interesan las de al menos dos pasos,
// donde el resultado de una llamada se usa para llamar a otra, y las que terminan desempaquetadas
// (`return jdbc.queryForObject(...)` en un método que devuelve `long`) o leyendo un campo de su
// resultado (`getSubscriber().eventos`), con dónde empiezan, y las
// que se pasan directo como argumento de otra llamada (`Splitter.on(PATH_SEPARATOR.value())`) o
// las devuelve un método no nulo (`return convert(a)`). Una llamada sin receptor dentro de una clase
// anidada o anónima lleva las clases que la encierran, de la más cercana a la más lejana: el método
// puede ser de una de afuera. Si la cadena es una llamada sin receptor, de dónde puede venir el
// null de cada argumento (`uncheckedCastNullableTToT(valor)`): si el método sólo devuelve ese
// parámetro, la llamada es tan nula como el argumento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chain {
    pub root: ChainRoot,
    pub steps: Vec<ChainStep>,
    pub dereferenced_at: Option<(usize, usize)>,
    pub passed_as: Option<Box<NullArgument>>,
    pub returned: Option<NullReturn>,
    pub nullable_root_arguments: Vec<usize>,
    pub enclosing: Vec<String>,
    pub forwarded: Vec<(usize, NullOrigin)>,
    pub exact_root: Option<ExactRoot>,
}

impl Chain {
    // Una cadena que es sólo su raíz: sin llamadas encima ni nada de lo que se aprende al recorrerla.
    pub const fn bare(root: ChainRoot) -> Self {
        Self {
            root,
            steps: Vec::new(),
            dereferenced_at: None,
            passed_as: None,
            returned: None,
            nullable_root_arguments: Vec::new(),
            enclosing: Vec::new(),
            forwarded: Vec::new(),
            exact_root: None,
        }
    }
}

// La cadena que termina en esta llamada, si no es parte de otra más larga ya vista. Una variable
// asignada desde una llamada no se sigue: el código real la chequea con `if (x == null) return;` y
// eso pide flujo de datos, no texto.
pub fn chain_of(
    invocation: Node<'_>,
    source: &[u8],
    variables: &Variables,
    facts: &mut NullFacts,
) -> Option<Chain> {
    if facts.seen.contains(&invocation.id()) {
        return None;
    }
    let (root, steps, enclosing) = walk(invocation, source, variables, facts)?;
    facts.remember_dereferenced(invocation, source);
    let field_read = field_read_at(invocation);
    if field_read.is_some() && is_stable_getter(invocation, source) {
        facts.remember_checked(invocation, source);
    }
    let dereferenced_at = unboxed_at(invocation, source)
        .or(field_read)
        .or_else(|| used_by_parent_at(invocation));
    let passed_as = facts.passed_as(invocation, source);
    let returned = returned_by_method(invocation, source);
    let interesting =
        steps.len() > 1 || dereferenced_at.is_some() || passed_as.is_some() || returned.is_some();
    interesting.then_some(Chain {
        root,
        steps,
        dereferenced_at,
        passed_as,
        returned,
        nullable_root_arguments: nullable_root_arguments(invocation, source),
        enclosing,
        forwarded: Vec::new(),
        exact_root: exact_root(invocation, source),
    })
}

// La cadena que da valor a una variable, de un paso o más (`manager.getCache(nombre)`).
pub fn origin_chain(invocation: Node<'_>, source: &[u8], variables: &Variables) -> Option<Chain> {
    let (root, steps, enclosing) = walk(invocation, source, variables, &mut NullFacts::default())?;
    Some(Chain {
        root,
        steps,
        dereferenced_at: None,
        passed_as: None,
        returned: None,
        nullable_root_arguments: nullable_root_arguments(invocation, source),
        enclosing,
        forwarded: Vec::new(),
        exact_root: exact_root(invocation, source),
    })
}

fn walk(
    invocation: Node<'_>,
    source: &[u8],
    variables: &Variables,
    facts: &mut NullFacts,
) -> Option<(ChainRoot, Vec<ChainStep>, Vec<String>)> {
    let mut steps = Vec::new();
    let mut current = invocation;
    loop {
        facts.seen.insert(current.id());
        let name = current.child_by_field_name(NAME_FIELD)?;
        let start = name.start_position();
        steps.push(ChainStep {
            name: text(name, source).to_owned(),
            arity: argument_count(current),
            line: one_based(start.row),
            column: one_based(start.column),
            checked: facts.is_checked(current, source) || guarded_by_non_empty(current, source),
            class_arguments: arguments_of_kind(current, CLASS_LITERAL),
            null_arguments: arguments_of_kind(current, NULL),
            text_arguments: text_arguments(current, source),
            argument_types: argument_types(current, source, variables),
            argument_roots: argument_roots(current, source, variables),
            passed_before: facts.passed_before(current, source),
            dereferenced: facts.was_dereferenced(current, source),
        });
        let Some(object) = current
            .child_by_field_name(OBJECT_FIELD)
            .filter(|object| object.kind() != THIS)
        else {
            steps.reverse();
            let mut enclosing = enclosing_types(current, source);
            let innermost = enclosing.first()?.clone();
            if enclosing.len() == 1 {
                enclosing.clear();
            }
            return Some((ChainRoot::Class(innermost), steps, enclosing));
        };
        if object.kind() == INVOCATION {
            current = object;
            continue;
        }
        steps.reverse();
        return receiver_root(object, source, variables).map(|root| (root, steps, Vec::new()));
    }
}

pub(super) fn argument_kind(argument: Node<'_>, source: &[u8]) -> ArgumentKind {
    match argument.kind() {
        STRING_LITERAL => ArgumentKind::Text,
        NULL => ArgumentKind::Null,
        FIELD_ACCESS if names_standard_charsets(argument.child_by_field_name(OBJECT_FIELD), source) => {
            ArgumentKind::Charset
        }
        INVOCATION if is_charset_factory(argument, source) => ArgumentKind::Charset,
        _ => ArgumentKind::Unknown,
    }
}

fn names_standard_charsets(object: Option<Node<'_>>, source: &[u8]) -> bool {
    object.is_some_and(|node| {
        text(node, source)
            .rsplit(QUALIFIER_SEPARATOR)
            .next()
            .is_some_and(|last| last == STANDARD_CHARSETS)
    })
}

fn is_charset_factory(invocation: Node<'_>, source: &[u8]) -> bool {
    let named = invocation
        .child_by_field_name(NAME_FIELD)
        .is_some_and(|name| CHARSET_FACTORIES.contains(&text(name, source)));
    named
        && invocation
            .child_by_field_name(OBJECT_FIELD)
            .is_some_and(|object| text(object, source) == CHARSET_TYPE)
}
