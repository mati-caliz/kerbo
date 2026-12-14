use std::collections::HashMap;
use std::rc::Rc;

use super::indent::Indentation;
use super::width::string_width;
use super::{Doc, GroupId, Line};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Break,
    Flat,
}

#[derive(Debug, Clone)]
pub struct Command {
    pub indent: Rc<Indentation>,
    pub mode: Mode,
    pub doc: Doc,
}

// Lo que mira `fits` además del próximo documento: los comandos que siguen (o ninguno), el ancho
// que queda, si hay un comentario de fin de línea pendiente y si los grupos tienen que ir planos.
pub struct Measure<'state> {
    pub rest: &'state [Command],
    pub width: isize,
    pub has_line_suffix: bool,
    pub group_modes: &'state HashMap<GroupId, Mode>,
    pub must_be_flat: bool,
}

pub fn signed(value: usize) -> isize {
    isize::try_from(value).unwrap_or(isize::MAX)
}

pub fn trailing_indentation(text: &str) -> usize {
    text.len()
        .saturating_sub(text.trim_end_matches([' ', '\t']).len())
}

pub fn group_mode(
    group_modes: &HashMap<GroupId, Mode>,
    group_id: Option<GroupId>,
    mode: Mode,
) -> Option<Mode> {
    group_id.map_or(Some(mode), |id| group_modes.get(&id).copied())
}

enum Next {
    Measure(Mode, Doc),
    Continue,
    Done,
}

struct Fits<'state> {
    measure: Measure<'state>,
    remaining: isize,
    rest_index: usize,
    pending_space: bool,
    output: String,
    commands: Vec<(Mode, Doc)>,
}

impl Fits<'_> {
    // El próximo documento a medir: de los pendientes o, si no quedan, de los comandos que siguen.
    fn next(&mut self) -> Next {
        if let Some((mode, doc)) = self.commands.pop() {
            return Next::Measure(mode, doc);
        }
        if self.rest_index == 0 {
            return Next::Done;
        }
        self.rest_index = self.rest_index.saturating_sub(1);
        if let Some(command) = self.measure.rest.get(self.rest_index) {
            self.commands.push((command.mode, command.doc.clone()));
        }
        Next::Continue
    }

    fn text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if self.pending_space {
            self.output.push(' ');
            self.remaining = self.remaining.saturating_sub(1);
            self.pending_space = false;
        }
        self.output.push_str(text);
        self.remaining = self.remaining.saturating_sub(signed(string_width(text)));
    }

    fn group(&mut self, mode: Mode, group: &super::Group) -> Option<bool> {
        let should_break = group.should_break.get();
        if self.measure.must_be_flat && should_break {
            return Some(false);
        }
        let group_mode = if should_break { Mode::Break } else { mode };
        let contents = match (&group.expanded_states, group_mode) {
            (Some(states), Mode::Break) => states.last().cloned().unwrap_or_else(|| group.contents.clone()),
            (Some(_) | None, Mode::Break | Mode::Flat) => group.contents.clone(),
        };
        self.commands.push((group_mode, contents));
        None
    }

    fn line(&mut self, mode: Mode, line: Line) -> Option<bool> {
        if mode == Mode::Break || line.is_hard() {
            return Some(true);
        }
        if line != Line::Soft {
            self.pending_space = true;
        }
        None
    }

    // Un paso de `fits`: `Some` si ya se sabe si entra.
    fn step(&mut self, mode: Mode, doc: Doc) -> Option<bool> {
        match doc {
            Doc::Text(text) => self.text(&text),
            Doc::Array(parts) => self
                .commands
                .extend(parts.iter().rev().map(|part| (mode, part.clone()))),
            Doc::Fill(parts, offset) => {
                let parts = parts.get(offset..).unwrap_or_default();
                self.commands
                    .extend(parts.iter().rev().map(|part| (mode, part.clone())));
            }
            Doc::Indent(contents) | Doc::Align(_, contents) | Doc::Label(_, contents) => {
                self.commands.push((mode, (*contents).clone()));
            }
            Doc::IndentIfBreak(indent_if_break) => {
                self.commands.push((mode, indent_if_break.contents.clone()));
            }
            Doc::Trim => {
                let count = trailing_indentation(&self.output);
                self.output.truncate(self.output.len().saturating_sub(count));
                self.remaining = self.remaining.saturating_add(signed(count));
            }
            Doc::Group(group) => return self.group(mode, &group),
            Doc::IfBreak(if_break) => {
                let resolved =
                    group_mode(self.measure.group_modes, if_break.group_id, mode).unwrap_or(Mode::Flat);
                let contents = match resolved {
                    Mode::Break => &if_break.break_contents,
                    Mode::Flat => &if_break.flat_contents,
                };
                self.commands.push((mode, contents.clone()));
            }
            Doc::Line(line) => return self.line(mode, line),
            Doc::LineSuffix(_) => self.measure.has_line_suffix = true,
            Doc::LineSuffixBoundary => {
                if self.measure.has_line_suffix {
                    return Some(false);
                }
            }
            Doc::BreakParent => {}
        }
        None
    }
}

// `fits`: si lo que sigue entra en lo que queda de la línea, hasta el próximo salto.
pub fn fits(first_mode: Mode, first: Doc, measure: Measure<'_>) -> bool {
    let rest_index = measure.rest.len();
    let mut state = Fits {
        remaining: measure.width,
        measure,
        rest_index,
        pending_space: false,
        output: String::new(),
        commands: vec![(first_mode, first)],
    };
    while state.remaining >= 0 {
        match state.next() {
            Next::Done => return true,
            Next::Continue => {}
            Next::Measure(mode, doc) => {
                if let Some(result) = state.step(mode, doc) {
                    return result;
                }
            }
        }
    }
    false
}
