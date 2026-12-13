use std::collections::HashMap;

use super::doc::BreakTag;
use super::input::{JavaInput, Tok};
use super::newlines::{has_newline_at, is_guava_whitespace, is_newline};

// `OpsBuilder.BlankLineWanted`: sí, no, lo que había, o sí si alguno de los cortes se tomó.
#[derive(Debug, Clone)]
pub enum BlankLineWanted {
    Yes,
    No,
    Preserve,
    Conditional(Vec<BreakTag>),
}

impl BlankLineWanted {
    fn wanted(&self) -> Option<bool> {
        match self {
            Self::Yes => Some(true),
            Self::No => Some(false),
            Self::Preserve => None,
            Self::Conditional(tags) => tags.iter().any(|tag| tag.get().unwrap_or(false)).then_some(true),
        }
    }

    fn merge(self, other: Self) -> Self {
        match (self, other) {
            (Self::Conditional(mut tags), Self::Conditional(more)) => {
                tags.extend(more);
                Self::Conditional(tags)
            }
            (Self::Conditional(_), other) => other,
            (simple, _) => simple,
        }
    }
}

type Range = Option<(usize, usize)>;

fn union(first: Range, second: Range) -> Range {
    match (first, second) {
        (None, other) | (other, None) => other,
        (Some((low, high)), Some((other_low, other_high))) => {
            Some((low.min(other_low), high.max(other_high)))
        }
    }
}

// Lo que el recorrido del árbol le deja a la salida: líneas en blanco pedidas y los tramos que se
// pueden formatear por separado.
#[derive(Debug, Default)]
pub struct OutputMarks {
    blank_lines: HashMap<usize, BlankLineWanted>,
    partial_format_ranges: Vec<(usize, usize)>,
}

impl OutputMarks {
    pub fn blank_line(&mut self, index: usize, wanted: BlankLineWanted) {
        let merged = match self.blank_lines.remove(&index) {
            Some(existing) => existing.merge(wanted),
            None => wanted,
        };
        self.blank_lines.insert(index, merged);
    }

    pub fn mark_for_partial_format(&mut self, low: usize, high: usize) {
        self.partial_format_ranges.push((low, high));
    }

    fn partial_range_containing(&self, index: usize) -> Option<(usize, usize)> {
        let mut merged: Vec<(usize, usize)> = self.partial_format_ranges.clone();
        merged.sort_unstable();
        let mut connected: Vec<(usize, usize)> = Vec::new();
        for (low, high) in merged {
            match connected.last_mut() {
                Some(last) if low <= last.1 => last.1 = last.1.max(high),
                _ => connected.push((low, high)),
            }
        }
        connected
            .into_iter()
            .find(|(low, high)| *low <= index && index <= *high)
    }
}

// `JavaOutput`: junta lo que escribe el documento en líneas, conserva las líneas en blanco del
// fuente donde corresponde y recuerda qué pedazos del fuente fueron a cada línea.
#[derive(Debug)]
pub struct JavaOutput<'input> {
    input: &'input JavaInput,
    marks: OutputMarks,
    line_separator: &'static str,
    lines: Vec<String>,
    ranges: Vec<Range>,
    input_line: usize,
    last_k: Option<usize>,
    newlines_pending: usize,
    line_builder: String,
    spaces_pending: String,
}

fn is_comment(text: &str) -> bool {
    text.starts_with("//") || text.starts_with("/*")
}

impl<'input> JavaOutput<'input> {
    pub const fn new(input: &'input JavaInput, marks: OutputMarks, line_separator: &'static str) -> Self {
        Self {
            input,
            marks,
            line_separator,
            lines: Vec::new(),
            ranges: Vec::new(),
            input_line: 0,
            last_k: None,
            newlines_pending: 0,
            line_builder: String::new(),
            spaces_pending: String::new(),
        }
    }

    fn advance_input_lines(&mut self, low: usize) -> bool {
        let mut saw_newlines = false;
        while self.input_line < self.input.line_count() {
            let line_range = self.input.ranges_of_line(self.input_line);
            match line_range {
                None => saw_newlines = true,
                Some((_, high)) if high <= low => {}
                Some(_) => break,
            }
            self.input_line = self.input_line.saturating_add(1);
        }
        saw_newlines
    }

    pub fn append(&mut self, text: &str, range: Range) {
        if let Some((low, _)) = range {
            let saw_newlines = self.advance_input_lines(low);
            let wanted = self
                .last_k
                .and_then(|last| self.marks.blank_lines.get(&last))
                .map_or(Some(false), BlankLineWanted::wanted);
            if (saw_newlines && is_comment(text)) || wanted.unwrap_or(saw_newlines) {
                self.newlines_pending = self.newlines_pending.saturating_add(1);
            }
        }
        if is_newline(text) {
            if self.newlines_pending == 0 {
                self.newlines_pending = 1;
            }
            self.spaces_pending.clear();
        } else {
            self.append_characters(text, range);
        }
        if let Some((_, high)) = range {
            self.last_k = Some(high);
        }
    }

    // Los saltos pendientes se vuelven líneas antes del primer carácter visible.
    fn flush_pending_newlines(&mut self) -> bool {
        let had_newlines = self.newlines_pending > 0;
        while self.newlines_pending > 0 {
            if !self.lines.is_empty() || !self.line_builder.is_empty() {
                self.lines.push(std::mem::take(&mut self.line_builder));
            }
            self.newlines_pending = self.newlines_pending.saturating_sub(1);
        }
        had_newlines
    }

    fn record_range(&mut self, range: Range) {
        let line = self.lines.len();
        if self.ranges.len() <= line {
            self.ranges.resize(line.saturating_add(1), None);
        }
        if let Some(slot) = self.ranges.get_mut(line) {
            *slot = union(*slot, range);
        }
    }

    fn append_visible(&mut self, character: char, range: Range, ranges_set: &mut bool) {
        if self.flush_pending_newlines() {
            *ranges_set = false;
        }
        self.line_builder.push_str(&self.spaces_pending);
        self.spaces_pending.clear();
        self.line_builder.push(character);
        if range.is_some() && !*ranges_set {
            self.record_range(range);
            *ranges_set = true;
        }
    }

    fn append_characters(&mut self, text: &str, range: Range) {
        let mut ranges_set = false;
        let mut characters = text.chars().peekable();
        while let Some(character) = characters.next() {
            if character == '\r' && characters.peek() == Some(&'\n') {
                characters.next();
            }
            match character {
                ' ' | '\t' => self.spaces_pending.push(character),
                '\r' | '\n' => {
                    self.spaces_pending.clear();
                    self.newlines_pending = self.newlines_pending.saturating_add(1);
                }
                _ => self.append_visible(character, range, &mut ranges_set),
            }
        }
    }

    pub fn indent(&mut self, indent: usize) {
        self.spaces_pending.push_str(&" ".repeat(indent));
    }

    pub fn flush(&mut self) {
        let last_line = std::mem::take(&mut self.line_builder);
        if !last_line.chars().all(is_guava_whitespace) {
            self.lines.push(last_line);
        }
        let line_count = self.lines.len();
        if self.ranges.len() < line_count {
            self.ranges.resize(line_count, None);
        }
        let k_n = self.input.k_n;
        self.ranges.push(Some((k_n, k_n.saturating_add(1))));
    }

    // `makeKToIJ`: para cada pedazo numerado, las líneas de salida donde quedó.
    fn k_to_lines(&self) -> HashMap<usize, (usize, usize)> {
        let mut map: HashMap<usize, (usize, usize)> = HashMap::new();
        for (line, range) in self
            .ranges
            .iter()
            .enumerate()
            .take(self.lines.len().saturating_add(1))
        {
            let Some((low, high)) = range else {
                continue;
            };
            for k in *low..*high {
                let next_line = line.saturating_add(1);
                map.entry(k)
                    .and_modify(|lines| lines.1 = next_line)
                    .or_insert((line, next_line));
            }
        }
        map
    }

    // El tramo formateable del archivo entero, como pedazos de inicio y de fin.
    fn breakable_toks(&self) -> Option<(&'input Tok, &'input Tok)> {
        let input = self.input;
        let (low_token, high_token) = input.character_range_to_token_range(0, input.text.len())?;
        let low_index = low_token.min(input.k_n);
        let high_index = high_token.saturating_sub(1).min(input.k_n);
        let (low, _) = self.marks.partial_range_containing(low_index)?;
        let (_, high) = self.marks.partial_range_containing(high_index)?;
        let start_token = input.tokens.get(self.token_with_k(low)?)?;
        let end_token = input.tokens.get(self.token_with_k(high)?)?;
        Some((
            input.tok(input.start_tok(start_token)),
            input.tok(input.end_tok(end_token)),
        ))
    }

    fn first_replaced_line(&self, start_line: usize) -> usize {
        let mut line = start_line;
        while line > 0
            && self
                .lines
                .get(line.saturating_sub(1))
                .is_some_and(String::is_empty)
        {
            line = line.saturating_sub(1);
        }
        line
    }

    // Hasta dónde se reemplaza: los espacios que siguen, menos el último salto de línea.
    fn replace_end(&self, end_tok: &Tok) -> (usize, Option<usize>) {
        let text = &self.input.text;
        let mut replace_to = if end_tok.index == Some(self.input.k_n.saturating_sub(1)) {
            text.len()
        } else {
            end_tok.end().min(text.len())
        };
        let mut newline = None;
        while let Some(next) = text.get(replace_to..).and_then(|rest| rest.chars().next()) {
            if !is_guava_whitespace(next) {
                break;
            }
            if let Some(length) = has_newline_at(text, replace_to) {
                newline = Some(replace_to);
                replace_to = replace_to.saturating_add(length);
            } else {
                replace_to = replace_to.saturating_add(next.len_utf8());
            }
        }
        (newline.unwrap_or(replace_to), newline)
    }

    fn trailing_blank_lines(&self, first_line: usize, newline: Option<usize>, replacement: &mut String) {
        for after in self.lines.iter().skip(first_line) {
            let Some(index) = after.find(|character: char| !is_guava_whitespace(character)) else {
                replacement.push_str(self.line_separator);
                continue;
            };
            if newline.is_none() {
                replacement.push_str(after.get(..index).unwrap_or_default());
            }
            return;
        }
    }

    // `getFormatReplacements` y `applyReplacements` para el archivo entero.
    pub fn formatted(&self) -> String {
        let text = &self.input.text;
        let Some((start_tok, end_tok)) = self.breakable_toks() else {
            return text.clone();
        };
        let k_to_lines = self.k_to_lines();
        let mut replace_from = start_tok.position;
        while let Some(previous) = text
            .get(..replace_from)
            .and_then(|before| before.chars().next_back())
        {
            if !is_guava_whitespace(previous) {
                break;
            }
            replace_from = replace_from.saturating_sub(previous.len_utf8());
        }
        let start_line = start_tok
            .index
            .and_then(|index| k_to_lines.get(&index))
            .map_or(0, |lines| lines.0);
        let last_line = end_tok
            .index
            .and_then(|index| k_to_lines.get(&index))
            .map_or(0, |lines| lines.1);
        let first_line = self.first_replaced_line(start_line);
        let mut replacement = String::new();
        for (line, output_line) in self.lines.iter().enumerate().take(last_line).skip(first_line) {
            if line > 0 {
                replacement.push_str(self.line_separator);
            }
            replacement.push_str(output_line);
        }
        let (replace_to, newline) = self.replace_end(end_tok);
        if newline.is_none() {
            replacement.push_str(self.line_separator);
        }
        self.trailing_blank_lines(last_line.max(first_line), newline, &mut replacement);
        let mut result = String::with_capacity(text.len());
        result.push_str(text.get(..replace_from).unwrap_or_default());
        result.push_str(&replacement);
        result.push_str(text.get(replace_to..).unwrap_or_default());
        result
    }

    fn token_with_k(&self, k: usize) -> Option<usize> {
        self.input.tokens.iter().position(|token| {
            std::iter::once(&token.tok)
                .chain(&token.before)
                .chain(&token.after)
                .any(|tok| self.input.tok(*tok).index == Some(k))
        })
    }
}
