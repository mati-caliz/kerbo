use tree_sitter::Node;

use super::java::{IDENTIFIER, VARIABLE_DECLARATOR, text};
use crate::syntax::fields::{
    ALTERNATIVE_FIELD, CONDITION_FIELD, CONSEQUENCE_FIELD, LEFT_FIELD, NAME_FIELD, OPERAND_FIELD,
    OPERATOR_FIELD, PARAMETERS_FIELD, RIGHT_FIELD,
};
use crate::syntax::named_children;

const IF: &str = "if_statement";
const SWITCH: &str = "switch_expression";
const SWITCH_BLOCK: &str = "switch_block";
pub(super) const GROUP: &str = "switch_block_statement_group";
const RULE: &str = "switch_rule";
const LABEL: &str = "switch_label";
const PARENTHESIZED: &str = "parenthesized_expression";
const UNARY: &str = "unary_expression";
const BINARY: &str = "binary_expression";
const NOT: &str = "!";
const AND: &str = "&&";
const OR: &str = "||";
const EQUALS: &str = "==";
const NOT_EQUALS: &str = "!=";
const TRUE: &str = "true";
const FALSE: &str = "false";
const LITERALS: &[&str] = &[TRUE, FALSE, "null_literal", "decimal_integer_literal"];
const COMMENTS: &[&str] = &["line_comment", "block_comment"];
const JUMPS: &[&str] = &[
    "break_statement",
    "return_statement",
    "throw_statement",
    "continue_statement",
    "yield_statement",
];
const DECLARATION: &str = "local_variable_declaration";
const NAMED_DECLARATIONS: &[&str] = &[
    "formal_parameter",
    "spread_parameter",
    "catch_formal_parameter",
    "resource",
];
const ENHANCED_FOR: &str = "enhanced_for_statement";
const SCOPE_LIMITS: &[&str] = &["class_body", "interface_body", "enum_body", "program"];

// Una rama de un `if` o de un `switch` y lo que su condición fija al entrar: el `if` (o el
// `switch`) cuyo estado previo es la base, su condición y cada variable con el literal que vale.
pub(super) struct Branch<'tree> {
    pub(super) owner: Node<'tree>,
    pub(super) condition: Node<'tree>,
    pub(super) facts: Vec<(String, String)>,
}

pub(super) fn branch_of<'tree>(container: Node<'tree>, source: &[u8]) -> Option<Branch<'tree>> {
    let parent = container.parent()?;
    match parent.kind() {
        IF => if_branch(container, parent, source),
        SWITCH_BLOCK if container.kind() == GROUP => {
            let facts = if falls_into(container) {
                Vec::new()
            } else {
                case_facts(container, parent.parent()?, source)
            };
            switch_branch(parent.parent()?, facts)
        }
        RULE => {
            let switch = parent.parent()?.parent()?;
            switch_branch(switch, case_facts(parent, switch, source))
        }
        _ => None,
    }
}

fn if_branch<'tree>(container: Node<'tree>, statement: Node<'tree>, source: &[u8]) -> Option<Branch<'tree>> {
    let condition = statement.child_by_field_name(CONDITION_FIELD)?;
    let holds = if is_field(statement, CONSEQUENCE_FIELD, container) {
        true
    } else if is_field(statement, ALTERNATIVE_FIELD, container) {
        false
    } else {
        return None;
    };
    let mut facts = Vec::new();
    collect_facts(condition, holds, source, &mut facts);
    Some(Branch {
        owner: statement,
        condition,
        facts,
    })
}

fn switch_branch(switch: Node<'_>, facts: Vec<(String, String)>) -> Option<Branch<'_>> {
    (switch.kind() == SWITCH).then_some(())?;
    Some(Branch {
        owner: switch,
        condition: switch.child_by_field_name(CONDITION_FIELD)?,
        facts,
    })
}

fn is_field(parent: Node<'_>, field: &str, child: Node<'_>) -> bool {
    parent
        .child_by_field_name(field)
        .is_some_and(|node| node.id() == child.id())
}

// Lo que vale cada variable cuando la condición da `holds`: `x`, `!x`, `x == literal`, `x !=
// literal`, y las dos mitades de un `&&` verdadero o de un `||` falso.
fn collect_facts(condition: Node<'_>, holds: bool, source: &[u8], facts: &mut Vec<(String, String)>) {
    match condition.kind() {
        PARENTHESIZED => {
            if let [inner] = named_children(condition).as_slice() {
                collect_facts(*inner, holds, source, facts);
            }
        }
        IDENTIFIER => facts.push((
            text(condition, source).to_owned(),
            (if holds { TRUE } else { FALSE }).to_owned(),
        )),
        UNARY if operator(condition, source) == Some(NOT) => {
            if let Some(operand) = condition.child_by_field_name(OPERAND_FIELD) {
                collect_facts(operand, !holds, source, facts);
            }
        }
        BINARY => binary_facts(condition, holds, source, facts),
        _ => {}
    }
}

fn binary_facts(condition: Node<'_>, holds: bool, source: &[u8], facts: &mut Vec<(String, String)>) {
    let (Some(left), Some(right)) = (
        condition.child_by_field_name(LEFT_FIELD),
        condition.child_by_field_name(RIGHT_FIELD),
    ) else {
        return;
    };
    match operator(condition, source) {
        Some(AND) if holds => {
            collect_facts(left, holds, source, facts);
            collect_facts(right, holds, source, facts);
        }
        Some(OR) if !holds => {
            collect_facts(left, holds, source, facts);
            collect_facts(right, holds, source, facts);
        }
        Some(EQUALS) if holds => facts.extend(compared(left, right, source)),
        Some(NOT_EQUALS) if !holds => facts.extend(compared(left, right, source)),
        _ => {}
    }
}

fn compared(left: Node<'_>, right: Node<'_>, source: &[u8]) -> Option<(String, String)> {
    let (variable, literal) = if left.kind() == IDENTIFIER {
        (left, right)
    } else {
        (right, left)
    };
    (variable.kind() == IDENTIFIER && LITERALS.contains(&literal.kind())).then(|| {
        (
            text(variable, source).to_owned(),
            text(literal, source).to_owned(),
        )
    })
}

fn operator<'source>(node: Node<'_>, source: &'source [u8]) -> Option<&'source str> {
    node.child_by_field_name(OPERATOR_FIELD)
        .map(|operator| text(operator, source))
}

// Un `case` de un solo literal sobre `switch (x)`: adentro, `x` vale ese literal.
fn case_facts(case: Node<'_>, switch: Node<'_>, source: &[u8]) -> Vec<(String, String)> {
    let Some(selector) = switch
        .child_by_field_name(CONDITION_FIELD)
        .and_then(|condition| unwrapped(condition))
        .filter(|selector| selector.kind() == IDENTIFIER)
    else {
        return Vec::new();
    };
    let labels: Vec<Node<'_>> = named_children(case)
        .into_iter()
        .filter(|child| child.kind() == LABEL)
        .collect();
    let [label] = labels.as_slice() else {
        return Vec::new();
    };
    match named_children(*label).as_slice() {
        [literal] if LITERALS.contains(&literal.kind()) => vec![(
            text(selector, source).to_owned(),
            text(*literal, source).to_owned(),
        )],
        _ => Vec::new(),
    }
}

fn unwrapped(condition: Node<'_>) -> Option<Node<'_>> {
    if condition.kind() != PARENTHESIZED {
        return Some(condition);
    }
    match named_children(condition).as_slice() {
        [inner] => unwrapped(*inner),
        _ => None,
    }
}

// Si el grupo anterior del `switch` puede seguir de largo hasta este.
fn falls_into(group: Node<'_>) -> bool {
    let Some(previous) = group.prev_named_sibling() else {
        return false;
    };
    previous.kind() == GROUP
        && !named_children(previous)
            .into_iter()
            .rfind(|child| !COMMENTS.contains(&child.kind()))
            .is_some_and(|last| JUMPS.contains(&last.kind()))
}

// Si `name` en `at` es una variable local o un parámetro (declarado antes, en un ámbito que lo
// encierra) y no un campo.
pub(super) fn is_local(name: &str, at: Node<'_>, source: &[u8]) -> bool {
    for scope in std::iter::successors(at.parent(), Node::parent) {
        if SCOPE_LIMITS.contains(&scope.kind()) {
            return false;
        }
        if declares(scope, name, at, source) {
            return true;
        }
    }
    false
}

fn declares(scope: Node<'_>, name: &str, at: Node<'_>, source: &[u8]) -> bool {
    let before = |node: &Node<'_>| node.start_byte() < at.start_byte();
    let named = |node: Node<'_>| {
        node.child_by_field_name(NAME_FIELD)
            .is_some_and(|declared| text(declared, source) == name)
    };
    if scope.kind() == ENHANCED_FOR && named(scope) {
        return true;
    }
    let parameters = scope.child_by_field_name(PARAMETERS_FIELD);
    if parameters.is_some_and(|parameter| parameter.kind() == IDENTIFIER && text(parameter, source) == name) {
        return true;
    }
    let listed = parameters.map(named_children).unwrap_or_default();
    if listed
        .iter()
        .any(|parameter| parameter.kind() == IDENTIFIER && text(*parameter, source) == name)
    {
        return true;
    }
    named_children(scope)
        .into_iter()
        .chain(listed)
        .filter(before)
        .any(|child| match child.kind() {
            DECLARATION => named_children(child)
                .into_iter()
                .filter(|declarator| declarator.kind() == VARIABLE_DECLARATOR)
                .any(named),
            kind if NAMED_DECLARATIONS.contains(&kind) => named(child),
            _ => false,
        })
}
