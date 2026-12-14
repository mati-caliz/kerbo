use super::token::{Flavor, Kind, Token};
use crate::formatter::java::newlines::utf16_len;

const CLASSIC_FOOTER_INDENT: usize = 4;
const MARKDOWN_FOOTER_INDENT: usize = 2;
const CLASSIC_PREFIX_WIDTH: usize = 3;
const MARKDOWN_PREFIX_WIDTH: usize = 4;
const LIST_INDENT: usize = 2;

// El espacio pedido entre dos tokens, de menor a mayor prioridad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Requested {
    None,
    Whitespace,
    Newline,
    BlankLine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Indent {
    List(usize),
    ListItem(usize),
}

impl Indent {
    const fn width(self) -> usize {
        match self {
            Self::List(width) | Self::ListItem(width) => width,
        }
    }

    const fn is_list(self) -> bool {
        matches!(self, Self::List(_))
    }
}

// Si se sigue dentro de un `<li>` de la lista de más adentro o de una etiqueta del pie.
#[derive(Debug, Default)]
struct Continuing {
    list_item: bool,
    footer_tag: bool,
}

// Si se está al principio de una línea y si ya se escribió algo que cuenta.
#[derive(Debug, Default)]
struct Line {
    at_start: bool,
    wrote_anything_significant: bool,
}

// `JavadocWriter` de un javadoc clásico: escribe los tokens partiendo las líneas al ancho máximo.
pub struct Writer {
    flavor: Flavor,
    block_indent: usize,
    max_line_length: usize,
    output: String,
    continuing: Continuing,
    indents: Vec<Indent>,
    open_lists: usize,
    remaining_on_line: isize,
    line: Line,
    requested: Requested,
    requested_moe_begin: Option<String>,
    indent_for_moe_end: String,
}

fn signed(value: usize) -> isize {
    isize::try_from(value).unwrap_or(isize::MAX)
}

impl Writer {
    pub const fn new(flavor: Flavor, block_indent: usize, max_line_length: usize) -> Self {
        Self {
            flavor,
            block_indent,
            max_line_length,
            output: String::new(),
            continuing: Continuing {
                list_item: false,
                footer_tag: false,
            },
            indents: Vec::new(),
            open_lists: 0,
            remaining_on_line: 0,
            line: Line {
                at_start: false,
                wrote_anything_significant: false,
            },
            requested: Requested::None,
            requested_moe_begin: None,
            indent_for_moe_end: String::new(),
        }
    }

    pub fn finish(self) -> String {
        self.output
    }

    fn request(&mut self, requested: Requested) {
        self.requested = self.requested.max(requested);
    }

    // `requestWhitespaceOrBlankLine`: en Markdown, una línea en blanco del texto se conserva.
    pub fn request_whitespace(&mut self, token: &Token) {
        if self.flavor == Flavor::Markdown && token.value.matches('\n').count() > 1 {
            self.request(Requested::BlankLine);
        } else {
            self.request(Requested::Whitespace);
        }
    }

    const fn prefix_width(&self) -> usize {
        match self.flavor {
            Flavor::Classic => CLASSIC_PREFIX_WIDTH,
            Flavor::Markdown => MARKDOWN_PREFIX_WIDTH,
        }
    }

    pub fn request_moe_begin(&mut self, token: &Token) {
        self.requested_moe_begin = Some(token.value.clone());
    }

    pub fn write_begin(&mut self) {
        if self.flavor == Flavor::Markdown {
            self.output.push_str("/// ");
            let used = self.block_indent.saturating_add(MARKDOWN_PREFIX_WIDTH);
            self.remaining_on_line = signed(self.max_line_length).saturating_sub(signed(used));
            return;
        }
        self.output.push_str("/**");
        self.write_newline(true);
    }

    pub fn write_end(&mut self) {
        if self.flavor == Flavor::Markdown {
            return;
        }
        self.output.push('\n');
        self.append_spaces(self.block_indent.saturating_add(1));
        self.output.push_str("*/");
    }

    pub fn write_footer_tag_start(&mut self, token: &Token) {
        self.continuing.list_item = false;
        self.indents.clear();
        self.open_lists = 0;
        if self.continuing.footer_tag {
            self.continuing.footer_tag = false;
            self.request(Requested::Newline);
        } else {
            self.request(Requested::BlankLine);
        }
        self.write_token(token);
        self.continuing.footer_tag = true;
    }

    pub fn write_snippet_begin(&mut self, token: &Token) {
        self.request(Requested::BlankLine);
        self.write_token(token);
    }

    pub fn write_snippet_end(&mut self, token: &Token) {
        self.write_token(token);
        self.request(Requested::BlankLine);
    }

    pub fn write_list_open(&mut self, token: &Token) {
        if self.flavor == Flavor::Classic {
            self.request(Requested::BlankLine);
        }
        self.write_token(token);
        self.continuing.list_item = false;
        let indent = if token.value.is_empty() { 0 } else { LIST_INDENT };
        self.indents.push(Indent::List(indent));
        self.open_lists = self.open_lists.saturating_add(1);
        self.request(Requested::Newline);
    }

    fn pop_until(&mut self, is_kind: fn(Indent) -> bool) {
        if let Some(index) = self.indents.iter().rposition(|indent| is_kind(*indent)) {
            self.indents.truncate(index);
        }
    }

    pub fn write_list_close(&mut self, token: &Token) {
        if self.flavor == Flavor::Classic {
            self.request(Requested::Newline);
        }
        self.pop_until(Indent::is_list);
        self.write_token(token);
        self.open_lists = self.open_lists.saturating_sub(1);
        if self.flavor == Flavor::Classic {
            self.request(Requested::BlankLine);
        }
    }

    pub fn write_list_item_open(&mut self, token: &Token) {
        self.request(Requested::Newline);
        if self.continuing.list_item {
            self.continuing.list_item = false;
            self.pop_until(|indent| !indent.is_list());
        }
        self.write_token(token);
        self.continuing.list_item = true;
        self.indents.push(Indent::ListItem(token.length()));
    }

    pub fn write_blank_line_before(&mut self, token: &Token) {
        self.request(Requested::BlankLine);
        self.write_token(token);
    }

    pub fn write_blank_line_after(&mut self, token: &Token) {
        self.write_token(token);
        self.request(Requested::BlankLine);
    }

    pub fn write_paragraph_open(&mut self, token: &Token) {
        if !self.line.wrote_anything_significant {
            return;
        }
        self.write_blank_line_before(token);
    }

    pub fn write_block_quote_open(&mut self, token: &Token) {
        self.write_blank_line_before(token);
        self.request(Requested::Newline);
    }

    pub fn write_block_quote_close(&mut self, token: &Token) {
        self.request(Requested::Newline);
        self.write_blank_line_after(token);
    }

    pub fn write_moe_end(&mut self, token: &Token) {
        self.requested = Requested::None;
        self.write_newline(false);
        let indent = self.indent_for_moe_end.clone();
        self.output.push_str(&indent);
        self.write_token(token);
        self.request(Requested::Newline);
    }

    pub fn write_html_comment(&mut self, token: &Token) {
        self.request(Requested::Newline);
        let mut lines = token.value.lines();
        if let Some(first) = lines.next() {
            self.write_token(&Token::new(Kind::HtmlComment, first));
        }
        for line in lines {
            self.write_newline(false);
            self.output.push_str(line);
            self.remaining_on_line = self.remaining_on_line.saturating_sub(signed(utf16_len(line)));
        }
        self.request(Requested::Newline);
    }

    pub fn write_br(&mut self, token: &Token) {
        self.write_token(token);
        self.request(Requested::Newline);
    }

    pub fn write_line_break_no_auto_indent(&mut self) {
        self.write_newline(false);
    }

    fn flush_whitespace(&mut self) {
        if self.requested_moe_begin.is_some() {
            self.request(Requested::Newline);
        }
        if !self.line.wrote_anything_significant {
            self.requested = Requested::None;
        }
        if self.flavor == Flavor::Classic
            && self.requested == Requested::BlankLine
            && (self.open_lists > 0 || self.continuing.footer_tag)
        {
            self.requested = Requested::Newline;
        }
        match self.requested {
            Requested::BlankLine => {
                self.write_blank_line();
                self.requested = Requested::None;
            }
            Requested::Newline => {
                self.write_newline(true);
                self.requested = Requested::None;
            }
            Requested::None | Requested::Whitespace => {}
        }
    }

    pub fn write_token(&mut self, token: &Token) {
        if token.value.is_empty() {
            return;
        }
        self.flush_whitespace();
        let need_whitespace = self.requested == Requested::Whitespace;
        let width = signed(token.length().saturating_add(usize::from(need_whitespace)));
        if !self.line.at_start && width > self.remaining_on_line {
            self.write_newline(true);
        }
        if !self.line.at_start && need_whitespace {
            self.output.push(' ');
            self.remaining_on_line = self.remaining_on_line.saturating_sub(1);
        }
        if let Some(moe_begin) = self.requested_moe_begin.take() {
            self.output.push_str(&moe_begin);
            self.indent_for_moe_end = self.inner_indent();
            self.line.wrote_anything_significant = true;
            self.request(Requested::Newline);
            self.write_token(token);
            return;
        }
        self.output.push_str(&token.value);
        if !token.kind.starts_line() {
            self.line.at_start = false;
        }
        self.remaining_on_line = self.remaining_on_line.saturating_sub(signed(token.length()));
        self.requested = Requested::None;
        self.line.wrote_anything_significant = true;
    }

    fn write_newline_start(&mut self) {
        self.output.push('\n');
        match self.flavor {
            Flavor::Classic => {
                self.append_spaces(self.block_indent.saturating_add(1));
                self.output.push('*');
            }
            Flavor::Markdown => {
                self.append_spaces(self.block_indent);
                self.output.push_str("///");
            }
        }
    }

    fn write_blank_line(&mut self) {
        self.write_newline_start();
        self.write_newline(true);
    }

    fn write_newline(&mut self, auto_indent: bool) {
        self.write_newline_start();
        self.append_spaces(1);
        let used = self.block_indent.saturating_add(self.prefix_width());
        self.remaining_on_line = signed(self.max_line_length).saturating_sub(signed(used));
        if auto_indent {
            let indent = self.inner_indent();
            self.output.push_str(&indent);
            self.remaining_on_line = self.remaining_on_line.saturating_sub(signed(indent.len()));
        }
        self.line.at_start = true;
    }

    fn inner_indent(&self) -> String {
        let footer = match (self.continuing.footer_tag, self.flavor) {
            (false, _) => 0,
            (true, Flavor::Classic) => CLASSIC_FOOTER_INDENT,
            (true, Flavor::Markdown) => MARKDOWN_FOOTER_INDENT,
        };
        let width = self.indents.iter().map(|indent| indent.width()).sum::<usize>();
        " ".repeat(footer.saturating_add(width))
    }

    fn append_spaces(&mut self, count: usize) {
        self.output.push_str(&" ".repeat(count));
    }
}
