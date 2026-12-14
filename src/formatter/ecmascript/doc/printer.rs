use std::collections::HashMap;
use std::rc::Rc;

use super::fits::{Command, Measure, Mode, fits, group_mode, signed, trailing_indentation};
use super::indent::{IndentOptions, Indentation};
use super::utilities::propagate_breaks;
use super::width::string_width;
use super::{Doc, Group, GroupId, Line, indent};

// Las opciones de Prettier que usa el impresor.
#[derive(Debug, Clone, Copy)]
pub struct PrintOptions {
    pub print_width: usize,
    pub tab_width: usize,
    pub use_tabs: bool,
}

impl PrintOptions {
    const fn indent_options(self) -> IndentOptions {
        IndentOptions {
            use_tabs: self.use_tabs,
            tab_width: self.tab_width,
        }
    }
}

// `PrintResult`: lo escrito, y desde dónde se puede recortar el espacio del final de la línea.
#[derive(Debug, Default)]
struct Output {
    text: String,
    settled: usize,
}

impl Output {
    fn trim(&mut self) -> usize {
        let unsettled = self.text.get(self.settled..).unwrap_or_default();
        let count = trailing_indentation(unsettled);
        self.text.truncate(self.text.len().saturating_sub(count));
        self.settled = self.text.len();
        count
    }
}

fn command(indent: &Rc<Indentation>, mode: Mode, doc: Doc) -> Command {
    Command {
        indent: Rc::clone(indent),
        mode,
        doc,
    }
}

// El estado de `printDocToString`.
struct Printer {
    options: PrintOptions,
    group_modes: HashMap<GroupId, Mode>,
    position: usize,
    should_remeasure: bool,
    line_suffix: Vec<Command>,
    output: Output,
    commands: Vec<Command>,
}

impl Printer {
    fn width(&self) -> isize {
        signed(self.options.print_width).saturating_sub(signed(self.position))
    }

    // Si entra con lo que sigue después (para un grupo).
    fn fits_with_rest(&self, next: &Command) -> bool {
        let measure = Measure {
            rest: &self.commands,
            width: self.width(),
            has_line_suffix: !self.line_suffix.is_empty(),
            group_modes: &self.group_modes,
            must_be_flat: false,
        };
        fits(next.mode, next.doc.clone(), measure)
    }

    // Si entra solo y sin grupos que corten (para un `fill`).
    fn fits_alone(&self, next: &Command) -> bool {
        let measure = Measure {
            rest: &[],
            width: self.width(),
            has_line_suffix: !self.line_suffix.is_empty(),
            group_modes: &self.group_modes,
            must_be_flat: true,
        };
        fits(next.mode, next.doc.clone(), measure)
    }

    // `printGroup`: plano si entra; si no, la primera versión expandida que entra, o la última.
    fn print_group(&mut self, current: &Command, group: &Group) -> Command {
        let should_break = group.should_break.get();
        if current.mode == Mode::Flat && !self.should_remeasure {
            let group_mode = if should_break { Mode::Break } else { Mode::Flat };
            return command(&current.indent, group_mode, group.contents.clone());
        }
        self.should_remeasure = false;
        let flat = command(&current.indent, Mode::Flat, group.contents.clone());
        if !should_break && self.fits_with_rest(&flat) {
            return flat;
        }
        let Some(states) = &group.expanded_states else {
            return command(&current.indent, Mode::Break, group.contents.clone());
        };
        if !should_break {
            let middle = states.get(1..states.len().saturating_sub(1)).unwrap_or_default();
            let fitting = middle
                .iter()
                .map(|state| command(&current.indent, Mode::Flat, state.clone()))
                .find(|candidate| self.fits_with_rest(candidate));
            if let Some(fitting) = fitting {
                return fitting;
            }
        }
        let last = states.last().cloned().unwrap_or_else(|| group.contents.clone());
        command(&current.indent, Mode::Break, last)
    }

    // `fill`: cada contenido y el espacio que lo sigue, planos si entran.
    fn print_fill(&mut self, current: &Command, parts: &Rc<[Doc]>, offset: usize) {
        let Some(content) = parts.get(offset).cloned() else {
            return;
        };
        let content_flat = command(&current.indent, Mode::Flat, content.clone());
        let content_break = command(&current.indent, Mode::Break, content.clone());
        let content_fits = self.fits_alone(&content_flat);
        let Some(whitespace) = parts.get(offset.saturating_add(1)).cloned() else {
            self.commands
                .push(if content_fits { content_flat } else { content_break });
            return;
        };
        let whitespace_flat = command(&current.indent, Mode::Flat, whitespace.clone());
        let whitespace_break = command(&current.indent, Mode::Break, whitespace.clone());
        let Some(second) = parts.get(offset.saturating_add(2)).cloned() else {
            let pair = if content_fits {
                [whitespace_flat, content_flat]
            } else {
                [whitespace_break, content_break]
            };
            self.commands.extend(pair);
            return;
        };
        let both = command(
            &current.indent,
            Mode::Flat,
            super::concat(vec![content, whitespace, second]),
        );
        let both_fit = self.fits_alone(&both);
        let rest = Doc::Fill(Rc::clone(parts), offset.saturating_add(2));
        self.commands.push(command(&current.indent, current.mode, rest));
        let pair = if both_fit {
            [whitespace_flat, content_flat]
        } else if content_fits {
            [whitespace_break, content_flat]
        } else {
            [whitespace_break, content_break]
        };
        self.commands.extend(pair);
    }

    fn print_line(&mut self, current: Command, line: Line) {
        if current.mode == Mode::Flat && !line.is_hard() {
            if line != Line::Soft {
                self.output.text.push(' ');
                self.position = self.position.saturating_add(1);
            }
            return;
        }
        if current.mode == Mode::Flat {
            self.should_remeasure = true;
        }
        if !self.line_suffix.is_empty() {
            let suffixes: Vec<Command> = self.line_suffix.drain(..).rev().collect();
            self.commands.push(current);
            self.commands.extend(suffixes);
            return;
        }
        if line == Line::Literal {
            let root = current.indent.root_indent();
            self.output.text.push('\n');
            self.output.text.push_str(&root.value);
            self.position = root.length;
        } else {
            self.output.trim();
            self.output.text.push('\n');
            self.output.text.push_str(&current.indent.value);
            self.position = current.indent.length;
        }
    }

    // `ifBreak` e `indentIfBreak`: según cómo quedó su grupo (o el modo actual, sin grupo).
    fn print_conditional(&mut self, current: &Command, group_id: Option<GroupId>, contents: (Doc, Doc)) {
        let (break_contents, flat_contents) = contents;
        match group_mode(&self.group_modes, group_id, current.mode) {
            Some(Mode::Break) => self
                .commands
                .push(command(&current.indent, current.mode, break_contents)),
            Some(Mode::Flat) => self
                .commands
                .push(command(&current.indent, current.mode, flat_contents)),
            None => {}
        }
    }

    fn print_text(&mut self, text: &str) {
        self.output.text.push_str(text);
        if !self.commands.is_empty() {
            self.position = self.position.saturating_add(string_width(text));
        }
    }

    fn nested(&mut self, current: &Command, indentation: Indentation, contents: &Doc) {
        self.commands
            .push(command(&Rc::new(indentation), current.mode, contents.clone()));
    }

    fn step(&mut self, current: Command) {
        match current.doc.clone() {
            Doc::Text(text) => self.print_text(&text),
            Doc::Array(parts) => {
                let children = parts
                    .iter()
                    .rev()
                    .map(|part| command(&current.indent, current.mode, part.clone()));
                self.commands.extend(children);
            }
            Doc::Indent(contents) => {
                let indented = current.indent.indented(self.options.indent_options());
                self.nested(&current, indented, &contents);
            }
            Doc::Align(alignment, contents) => {
                let aligned = current.indent.aligned(&alignment, self.options.indent_options());
                self.nested(&current, aligned, &contents);
            }
            Doc::Trim => self.position = self.position.saturating_sub(self.output.trim()),
            Doc::Group(group) => {
                let next = self.print_group(&current, &group);
                if let Some(id) = group.id {
                    self.group_modes.insert(id, next.mode);
                }
                self.commands.push(next);
            }
            Doc::Fill(parts, offset) => self.print_fill(&current, &parts, offset),
            Doc::IfBreak(if_break) => {
                let contents = (if_break.break_contents.clone(), if_break.flat_contents.clone());
                self.print_conditional(&current, if_break.group_id, contents);
            }
            Doc::IndentIfBreak(indent_if_break) => {
                let contents = indent_if_break.contents.clone();
                let pair = if indent_if_break.negate {
                    (contents.clone(), indent(contents))
                } else {
                    (indent(contents.clone()), contents)
                };
                self.print_conditional(&current, indent_if_break.group_id, pair);
            }
            Doc::LineSuffix(contents) => {
                self.line_suffix
                    .push(command(&current.indent, current.mode, (*contents).clone()));
            }
            Doc::LineSuffixBoundary => {
                if !self.line_suffix.is_empty() {
                    self.commands
                        .push(command(&current.indent, current.mode, Doc::Line(Line::Hard)));
                }
            }
            Doc::Line(line) => self.print_line(current, line),
            Doc::Label(_, contents) => {
                self.commands
                    .push(command(&current.indent, current.mode, (*contents).clone()));
            }
            Doc::BreakParent => {}
        }
    }
}

// `printDocToString`: reparte el documento en líneas de hasta `print_width` columnas.
pub fn print_doc_to_string(doc: &Doc, options: PrintOptions) -> String {
    propagate_breaks(doc);
    let mut printer = Printer {
        options,
        group_modes: HashMap::new(),
        position: 0,
        should_remeasure: false,
        line_suffix: Vec::new(),
        output: Output::default(),
        commands: vec![command(
            &Rc::new(Indentation::default()),
            Mode::Break,
            doc.clone(),
        )],
    };
    while let Some(current) = printer.commands.pop() {
        printer.step(current);
        if printer.commands.is_empty() && !printer.line_suffix.is_empty() {
            let suffixes: Vec<Command> = printer.line_suffix.drain(..).rev().collect();
            printer.commands.extend(suffixes);
        }
    }
    printer.output.text
}
