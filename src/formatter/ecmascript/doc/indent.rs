use std::rc::Rc;

use super::Align;

// Un paso de la sangría: un nivel, un ancho de `align` o una cadena de `align`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Indent,
    Width(usize),
    Text(Rc<str>),
}

// La sangría de `printer/indent.js`: el texto que va al principio de cada línea, su ancho, los pasos
// que la arman y la raíz a la que vuelve un `literalline` o un `dedentToRoot`.
#[derive(Debug, Clone, Default)]
pub struct Indentation {
    pub value: String,
    pub length: usize,
    pub queue: Vec<Step>,
    pub root: Option<Rc<Self>>,
}

// `useTabs` y `tabWidth`.
#[derive(Debug, Clone, Copy)]
pub struct IndentOptions {
    pub use_tabs: bool,
    pub tab_width: usize,
}

struct Builder {
    options: IndentOptions,
    value: String,
    length: usize,
    last_tabs: usize,
    last_spaces: usize,
}

impl Builder {
    fn apply(&mut self, step: &Step) {
        match step {
            Step::Indent => {
                self.flush();
                if self.options.use_tabs {
                    self.add_tabs(1);
                } else {
                    self.add_spaces(self.options.tab_width);
                }
            }
            Step::Text(text) => {
                self.flush();
                self.value.push_str(text);
                self.length = self.length.saturating_add(text.encode_utf16().count());
            }
            Step::Width(width) => {
                self.last_tabs = self.last_tabs.saturating_add(1);
                self.last_spaces = self.last_spaces.saturating_add(*width);
            }
        }
    }

    fn add_tabs(&mut self, count: usize) {
        self.value.push_str(&"\t".repeat(count));
        self.length = self
            .length
            .saturating_add(self.options.tab_width.saturating_mul(count));
    }

    fn add_spaces(&mut self, count: usize) {
        self.value.push_str(&" ".repeat(count));
        self.length = self.length.saturating_add(count);
    }

    fn flush(&mut self) {
        if self.options.use_tabs && self.last_tabs > 0 {
            self.add_tabs(self.last_tabs);
        } else if !self.options.use_tabs && self.last_spaces > 0 {
            self.add_spaces(self.last_spaces);
        }
        self.last_tabs = 0;
        self.last_spaces = 0;
    }
}

impl Indentation {
    pub fn root_indent(&self) -> Self {
        self.root.as_deref().cloned().unwrap_or_default()
    }

    // `generateIndent`: rehace el texto de la sangría con un paso más (o uno menos).
    fn generate(&self, step: Option<Step>, options: IndentOptions) -> Self {
        let mut queue = self.queue.clone();
        match step {
            Some(step) => queue.push(step),
            None => {
                queue.pop();
            }
        }
        let mut builder = Builder {
            options,
            value: String::new(),
            length: 0,
            last_tabs: 0,
            last_spaces: 0,
        };
        for each in &queue {
            builder.apply(each);
        }
        if builder.last_spaces > 0 {
            builder.add_spaces(builder.last_spaces);
        }
        Self {
            value: builder.value,
            length: builder.length,
            queue,
            root: self.root.clone(),
        }
    }

    pub fn indented(&self, options: IndentOptions) -> Self {
        self.generate(Some(Step::Indent), options)
    }

    // `makeAlign`.
    pub fn aligned(&self, alignment: &Align, options: IndentOptions) -> Self {
        match alignment {
            Align::Spaces(0) => self.clone(),
            Align::Text(text) if text.is_empty() => self.clone(),
            Align::Root => Self {
                root: Some(Rc::new(self.clone())),
                ..self.clone()
            },
            Align::ToRoot => self.root_indent(),
            Align::Dedent => self.generate(None, options),
            Align::Spaces(width) => self.generate(Some(Step::Width(*width)), options),
            Align::Text(text) => self.generate(Some(Step::Text(Rc::clone(text))), options),
        }
    }
}
