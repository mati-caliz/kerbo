mod fits;
mod indent;
mod printer;
mod utilities;
mod width;

#[cfg(test)]
mod tests;

use std::cell::Cell;
use std::rc::Rc;

pub use printer::{PrintOptions, print_doc_to_string};
pub use utilities::{can_break, will_break};

// El identificador de un grupo, para que un `ifBreak` o un `indentIfBreak` miren cómo quedó.
pub type GroupId = usize;

// Los saltos de línea de Prettier: `line` (espacio si entra), `softline` (nada si entra),
// `hardline` y `literalline` (siempre, el último sin sangría).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    Normal,
    Soft,
    Hard,
    Literal,
}

impl Line {
    pub const fn is_hard(self) -> bool {
        matches!(self, Self::Hard | Self::Literal)
    }
}

// El `n` de `align`: espacios, una cadena, `-1` (`dedent`), la raíz (`markAsRoot`) o volver a ella
// (`dedentToRoot`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Align {
    Spaces(usize),
    Text(Rc<str>),
    Dedent,
    Root,
    ToRoot,
}

#[derive(Debug)]
pub struct Group {
    pub id: Option<GroupId>,
    pub contents: Doc,
    pub should_break: Cell<bool>,
    pub expanded_states: Option<Rc<[Doc]>>,
}

#[derive(Debug)]
pub struct IfBreak {
    pub break_contents: Doc,
    pub flat_contents: Doc,
    pub group_id: Option<GroupId>,
}

#[derive(Debug)]
pub struct IndentIfBreak {
    pub contents: Doc,
    pub group_id: Option<GroupId>,
    pub negate: bool,
}

// El documento de Prettier (`Doc`): lo que el impresor reparte en líneas. Los grupos se comparten
// entre ramas (`conditionalGroup`), así que van en `Rc` y su `break` se marca en el lugar.
#[derive(Debug, Clone)]
pub enum Doc {
    Text(Rc<str>),
    Array(Rc<[Self]>),
    Indent(Rc<Self>),
    Align(Align, Rc<Self>),
    Trim,
    Group(Rc<Group>),
    Fill(Rc<[Self]>, usize),
    IfBreak(Rc<IfBreak>),
    IndentIfBreak(Rc<IndentIfBreak>),
    LineSuffix(Rc<Self>),
    LineSuffixBoundary,
    Line(Line),
    Label(Rc<str>, Rc<Self>),
    BreakParent,
}

impl Doc {
    // El nombre de una etiqueta (`label`), con que los printers reconocen un documento.
    pub fn label_name(&self) -> Option<&str> {
        match self {
            Self::Label(name, _) => Some(name),
            Self::Text(_)
            | Self::Array(_)
            | Self::Indent(_)
            | Self::Align(..)
            | Self::Trim
            | Self::Group(_)
            | Self::Fill(..)
            | Self::IfBreak(_)
            | Self::IndentIfBreak(_)
            | Self::LineSuffix(_)
            | Self::LineSuffixBoundary
            | Self::Line(_)
            | Self::BreakParent => None,
        }
    }
}

pub fn text(value: &str) -> Doc {
    Doc::Text(Rc::from(value))
}

pub fn empty() -> Doc {
    text("")
}

pub fn concat(parts: Vec<Doc>) -> Doc {
    Doc::Array(Rc::from(parts))
}

pub fn indent(contents: Doc) -> Doc {
    Doc::Indent(Rc::new(contents))
}

pub fn align(alignment: Align, contents: Doc) -> Doc {
    Doc::Align(alignment, Rc::new(contents))
}

pub fn dedent(contents: Doc) -> Doc {
    align(Align::Dedent, contents)
}

pub fn dedent_to_root(contents: Doc) -> Doc {
    align(Align::ToRoot, contents)
}

pub fn mark_as_root(contents: Doc) -> Doc {
    align(Align::Root, contents)
}

// Cómo se arma un grupo: con id, si tiene que cortar y sus versiones de menos a más expandida.
#[derive(Debug, Default)]
pub struct GroupOptions {
    pub id: Option<GroupId>,
    pub should_break: bool,
    pub expanded_states: Option<Vec<Doc>>,
}

pub fn group_with(contents: Doc, options: GroupOptions) -> Doc {
    Doc::Group(Rc::new(Group {
        id: options.id,
        contents,
        should_break: Cell::new(options.should_break),
        expanded_states: options.expanded_states.map(Rc::from),
    }))
}

pub fn group(contents: Doc) -> Doc {
    group_with(contents, GroupOptions::default())
}

// `conditionalGroup`: prueba las versiones en orden y se queda con la primera que entra.
pub fn conditional_group(states: Vec<Doc>) -> Doc {
    let contents = states.first().cloned().unwrap_or_else(empty);
    group_with(
        contents,
        GroupOptions {
            expanded_states: Some(states),
            ..GroupOptions::default()
        },
    )
}

pub fn fill(parts: Vec<Doc>) -> Doc {
    Doc::Fill(Rc::from(parts), 0)
}

pub fn if_break(break_contents: Doc, flat_contents: Doc, group_id: Option<GroupId>) -> Doc {
    Doc::IfBreak(Rc::new(IfBreak {
        break_contents,
        flat_contents,
        group_id,
    }))
}

pub fn indent_if_break(contents: Doc, group_id: Option<GroupId>, negate: bool) -> Doc {
    Doc::IndentIfBreak(Rc::new(IndentIfBreak {
        contents,
        group_id,
        negate,
    }))
}

pub fn line_suffix(contents: Doc) -> Doc {
    Doc::LineSuffix(Rc::new(contents))
}

pub fn label(name: &str, contents: Doc) -> Doc {
    if name.is_empty() {
        contents
    } else {
        Doc::Label(Rc::from(name), Rc::new(contents))
    }
}

pub const fn line() -> Doc {
    Doc::Line(Line::Normal)
}

pub const fn softline() -> Doc {
    Doc::Line(Line::Soft)
}

pub fn hardline() -> Doc {
    concat(vec![Doc::Line(Line::Hard), Doc::BreakParent])
}

pub fn literalline() -> Doc {
    concat(vec![Doc::Line(Line::Literal), Doc::BreakParent])
}

pub fn join(separator: &Doc, docs: Vec<Doc>) -> Doc {
    let mut parts = Vec::with_capacity(docs.len().saturating_mul(2));
    for (position, doc) in docs.into_iter().enumerate() {
        if position > 0 {
            parts.push(separator.clone());
        }
        parts.push(doc);
    }
    concat(parts)
}
