use super::dot::{
    dot_expression_args_and_paren, dot_expression_up_to_args, is_invocation, method_name, simple_names,
};
use super::type_names::type_prefix_length;
use super::{PLUS_FOUR, Visited, Visitor, ZERO};
use crate::formatter::java::doc::{BreakOp, BreakTag, FillMode, Indent, new_tag};
use std::collections::BTreeSet;
use tree_sitter::Node;

const LOG_METHODS: [&str; 16] = [
    "at",
    "atConfig",
    "atDebug",
    "atFine",
    "atFiner",
    "atFinest",
    "atInfo",
    "atMostEvery",
    "atSevere",
    "atWarning",
    "every",
    "log",
    "logVarargs",
    "perUnique",
    "withCause",
    "withStackTrace",
];

const STREAM_METHODS: [&str; 3] = ["stream", "parallelStream", "toBuilder"];

// `visitDot`: una cadena `a.b(c).d[e].f()` se arma como una lista de eslabones; los primeros
// que son un tipo o un prefijo conocido van juntos.
// Los prefijos que van juntos en una cadena, en el orden en que se descubren, y cómo se cortan.
pub struct Prefixes {
    pub positions: Vec<usize>,
    pub fill_mode: FillMode,
}

impl Prefixes {
    fn add(&mut self, position: usize) {
        if !self.positions.contains(&position) {
            self.positions.push(position);
        }
    }
}

pub fn dot_prefixes<'tree>(v: &Visitor<'tree>, stack: &[Node<'tree>], has_base: bool) -> Prefixes {
    let mut prefixes = Prefixes {
        positions: Vec::new(),
        fill_mode: FillMode::Independent,
    };
    if let Some(prefix) = type_prefix_length(&simple_names(v, stack)) {
        prefixes.add(prefix);
    }
    let invocations: Vec<usize> = stack
        .iter()
        .enumerate()
        .filter(|(_, item)| is_invocation(**item))
        .map(|(position, _)| position)
        .collect();
    let invocation_count = invocations
        .iter()
        .filter(|position| **position > 0 || has_base)
        .count();
    if invocation_count == 1
        && let Some(first) = invocations.first().copied().filter(|first| *first > 0)
    {
        prefixes.add(first);
    }
    if prefixes.positions.is_empty()
        && stack
            .first()
            .is_some_and(|first| matches!(first.kind(), "this" | "super"))
    {
        prefixes.add(1);
    }
    let stream_prefixes: Vec<usize> = invocations
        .into_iter()
        .filter(|position| {
            stack
                .get(*position)
                .is_some_and(|item| STREAM_METHODS.contains(&method_name(v, *item)))
        })
        .collect();
    if !stream_prefixes.is_empty() {
        prefixes.fill_mode = FillMode::Unified;
    }
    for prefix in stream_prefixes {
        prefixes.add(prefix);
    }
    prefixes
}

pub fn visit_dot_with_prefix<'tree>(
    v: &mut Visitor<'tree>,
    items: &[Node<'tree>],
    need_dot: bool,
    prefixes: &Prefixes,
) -> Visited {
    let prefix_fill_mode = prefixes.fill_mode;
    let prefixes = prefixes.positions.as_slice();
    let trailing_dereferences = prefixes
        .last()
        .is_some_and(|last| *last < items.len().saturating_sub(1));
    v.builder.open(PLUS_FOUR);
    for _ in prefixes {
        v.builder.open(ZERO);
    }
    let mut unconsumed: Vec<usize> = prefixes
        .iter()
        .copied()
        .collect::<BTreeSet<usize>>()
        .into_iter()
        .collect();
    let name_tag = new_tag();
    let mut need_dot = need_dot;
    for (position, item) in items.iter().enumerate() {
        if need_dot {
            let fill_mode = if unconsumed.first().is_some_and(|first| position <= *first) {
                prefix_fill_mode
            } else {
                FillMode::Unified
            };
            v.builder
                .add_break(BreakOp::filled(fill_mode, "").with_tag(Some(BreakTag::clone(&name_tag))));
            v.token(".")?;
        }
        let type_arguments_tag = new_tag();
        dot_expression_up_to_args(v, *item, Some(&type_arguments_tag))?;
        if unconsumed.first() == Some(&position) {
            v.builder.close();
            unconsumed.remove(0);
        }
        let type_arguments_indent = Indent::conditional(&type_arguments_tag, PLUS_FOUR, ZERO);
        let arguments_indent = Indent::conditional(
            &name_tag,
            PLUS_FOUR,
            if trailing_dereferences { PLUS_FOUR } else { ZERO },
        );
        dot_expression_args_and_paren(v, *item, type_arguments_indent, arguments_indent)?;
        need_dot = true;
    }
    v.builder.close();
    Ok(())
}

// `handleLogStatement`: las cadenas de Flogger (`logger.atInfo().log(...)`) cortan sólo antes
// del último eslabón.
pub fn handle_log_statement<'tree>(
    v: &mut Visitor<'tree>,
    node: Node<'tree>,
) -> Result<bool, super::Failure> {
    let name = method_name(v, node);
    if name != "log" && name != "logVarargs" {
        return Ok(false);
    }
    let mut parts = Vec::new();
    let mut current = node;
    while current.kind() == "method_invocation" {
        parts.insert(0, current);
        if !LOG_METHODS.contains(&method_name(v, current)) {
            return Ok(false);
        }
        match current.child_by_field_name("object") {
            Some(object) => current = object,
            None => return Ok(false),
        }
    }
    if current.kind() != "identifier" {
        return Ok(false);
    }
    parts.insert(0, current);
    let last = parts.len().saturating_sub(1);
    visit_dot_with_prefix(
        v,
        &parts,
        false,
        &Prefixes {
            positions: vec![last],
            fill_mode: FillMode::Independent,
        },
    )?;
    Ok(true)
}
