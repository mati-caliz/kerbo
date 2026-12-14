use std::collections::HashSet;
use std::rc::Rc;

use super::{Doc, Group};

// Lo que hace `traverseDoc` al entrar a un documento: seguir con sus hijos o no.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Visit {
    Children,
    Skip,
}

enum Pending<'doc> {
    Enter(&'doc Doc),
    Exit(&'doc Doc),
}

fn push_children<'doc>(doc: &'doc Doc, conditional_groups: bool, stack: &mut Vec<Pending<'doc>>) {
    match doc {
        Doc::Array(parts) | Doc::Fill(parts, _) => {
            stack.extend(parts.iter().rev().map(Pending::Enter));
        }
        Doc::IfBreak(if_break) => {
            stack.push(Pending::Enter(&if_break.flat_contents));
            stack.push(Pending::Enter(&if_break.break_contents));
        }
        Doc::Group(group) => match (&group.expanded_states, conditional_groups) {
            (Some(states), true) => stack.extend(states.iter().rev().map(Pending::Enter)),
            _ => stack.push(Pending::Enter(&group.contents)),
        },
        Doc::IndentIfBreak(indent_if_break) => stack.push(Pending::Enter(&indent_if_break.contents)),
        Doc::Align(_, contents)
        | Doc::Indent(contents)
        | Doc::Label(_, contents)
        | Doc::LineSuffix(contents) => {
            stack.push(Pending::Enter(contents));
        }
        Doc::Text(_) | Doc::Trim | Doc::LineSuffixBoundary | Doc::Line(_) | Doc::BreakParent => {}
    }
}

// `traverseDoc`: recorre el documento en orden, con una función al entrar y otra al salir.
fn traverse<'doc>(
    doc: &'doc Doc,
    conditional_groups: bool,
    on_enter: &mut dyn FnMut(&'doc Doc) -> Visit,
    on_exit: &mut dyn FnMut(&'doc Doc),
) {
    let mut stack = vec![Pending::Enter(doc)];
    while let Some(pending) = stack.pop() {
        let current = match pending {
            Pending::Exit(current) => {
                on_exit(current);
                continue;
            }
            Pending::Enter(current) => current,
        };
        stack.push(Pending::Exit(current));
        if on_enter(current) == Visit::Children {
            push_children(current, conditional_groups, &mut stack);
        }
    }
}

// `findInDoc`: si algún documento cumple la condición.
fn find_in_doc(doc: &Doc, matches: fn(&Doc) -> bool) -> bool {
    let mut found = false;
    traverse(
        doc,
        false,
        &mut |current| {
            if found {
                return Visit::Skip;
            }
            found = matches(current);
            Visit::Children
        },
        &mut |_| {},
    );
    found
}

// `willBreak`: si el documento corta seguro (un grupo marcado, un salto forzado o `breakParent`).
pub fn will_break(doc: &Doc) -> bool {
    find_in_doc(doc, |current| match current {
        Doc::Group(group) => group.should_break.get(),
        Doc::Line(line) => line.is_hard(),
        Doc::BreakParent => true,
        Doc::Text(_)
        | Doc::Array(_)
        | Doc::Indent(_)
        | Doc::Align(..)
        | Doc::Trim
        | Doc::Fill(..)
        | Doc::IfBreak(_)
        | Doc::IndentIfBreak(_)
        | Doc::LineSuffix(_)
        | Doc::LineSuffixBoundary
        | Doc::Label(..) => false,
    })
}

// `canBreak`: si el documento tiene algún salto de línea.
pub fn can_break(doc: &Doc) -> bool {
    find_in_doc(doc, |current| matches!(current, Doc::Line(_)))
}

fn break_parent_group(groups: &[&Group]) {
    if let Some(parent) = groups.last()
        && parent.expanded_states.is_none()
        && !parent.should_break.get()
    {
        parent.should_break.set(true);
    }
}

// `propagateBreaks`: un salto forzado o un grupo que corta hacen cortar a los grupos que lo
// contienen. Cada grupo compartido se recorre una sola vez.
pub fn propagate_breaks(doc: &Doc) {
    let mut visited: HashSet<*const Group> = HashSet::new();
    let groups: std::cell::RefCell<Vec<&Group>> = std::cell::RefCell::new(Vec::new());
    traverse(
        doc,
        true,
        &mut |current| {
            if matches!(current, Doc::BreakParent) {
                break_parent_group(&groups.borrow());
            }
            let Doc::Group(group) = current else {
                return Visit::Children;
            };
            groups.borrow_mut().push(group);
            if visited.insert(Rc::as_ptr(group)) {
                Visit::Children
            } else {
                Visit::Skip
            }
        },
        &mut |current| {
            if matches!(current, Doc::Group(_)) {
                let group = groups.borrow_mut().pop();
                if group.is_some_and(|group| group.should_break.get()) {
                    break_parent_group(&groups.borrow());
                }
            }
        },
    );
}
