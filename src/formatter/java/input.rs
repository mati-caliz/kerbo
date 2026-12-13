use super::lexer::{RawKind, raw_tokens};
use super::newlines::{count_newlines, ends_with_newline, line_starts, split_lines, utf16_len};
use super::tokens::build_tokens;

// Un pedazo del fuente tal como lo ve gjf: un token, un comentario, un salto de línea o un tramo de
// espacios. Los tokens y los comentarios llevan un número correlativo (`index`); el resto, ninguno.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tok {
    pub index: Option<usize>,
    pub text: String,
    pub position: usize,
    pub column: usize,
    pub is_token: bool,
}

impl Tok {
    pub fn is_newline(&self) -> bool {
        matches!(self.text.as_str(), "\n" | "\r" | "\r\n")
    }

    pub fn is_slash_slash_comment(&self) -> bool {
        self.text.starts_with("//")
    }

    pub fn is_slash_star_comment(&self) -> bool {
        self.text.starts_with("/*")
    }

    pub fn is_javadoc_comment(&self) -> bool {
        let is_javadoc_start = (self.text.starts_with("/**") && !self.text.starts_with("/***"))
            || (self.text.starts_with("///") && !self.text.starts_with("////"));
        is_javadoc_start && utf16_len(&self.text) > JAVADOC_MINIMUM_LENGTH
    }

    pub fn is_comment(&self) -> bool {
        self.is_slash_slash_comment() || self.is_slash_star_comment()
    }

    pub fn length(&self) -> usize {
        utf16_len(&self.text)
    }

    pub const fn end(&self) -> usize {
        self.position.saturating_add(self.text.len())
    }
}

const JAVADOC_MINIMUM_LENGTH: usize = 4;

// Un token con lo que lo rodea: los comentarios y espacios de antes y los de después hasta el fin
// de la línea. Todo se refiere a posiciones de `JavaInput::toks`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub tok: usize,
    pub before: Vec<usize>,
    pub after: Vec<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LexError {
    pub position: usize,
}

#[derive(Debug)]
pub struct JavaInput {
    pub text: String,
    pub toks: Vec<Tok>,
    pub tokens: Vec<Token>,
    pub k_n: usize,
    pub ranges: Vec<Option<(usize, usize)>>,
    pub line_count: usize,
    pub token_spans: Vec<(usize, usize)>,
    pub line_starts: Vec<usize>,
    pub missing: Tok,
}

impl JavaInput {
    pub fn new(text: &str) -> Result<Self, LexError> {
        let toks = build_toks(text)?;
        let k_n = toks.last().and_then(|tok| tok.index).unwrap_or_default();
        let ranges = compute_ranges(&toks);
        let tokens = build_tokens(&toks);
        let mut input = Self {
            text: text.to_owned(),
            toks,
            tokens,
            k_n,
            ranges,
            line_count: split_lines(text).len(),
            token_spans: Vec::new(),
            line_starts: line_starts(text),
            missing: Tok {
                index: None,
                text: String::new(),
                position: text.len(),
                column: 0,
                is_token: true,
            },
        };
        input.token_spans = input
            .tokens
            .iter()
            .map(|token| {
                let start = input.tok(input.start_tok(token)).position;
                let end = input.tok(input.end_tok(token));
                let upper = if end.text.is_empty() {
                    end.position
                } else {
                    end.end().saturating_sub(1)
                };
                (start, upper)
            })
            .collect();
        Ok(input)
    }

    pub fn tok(&self, index: usize) -> &Tok {
        self.toks.get(index).unwrap_or(&self.missing)
    }

    pub fn token_tok(&self, token: usize) -> &Tok {
        self.tokens
            .get(token)
            .map_or(&self.missing, |each| self.tok(each.tok))
    }

    pub const fn line_count(&self) -> usize {
        self.line_count
    }

    pub fn ranges_of_line(&self, line: usize) -> Option<(usize, usize)> {
        self.ranges.get(line).copied().flatten()
    }

    // `JavaOutput.startTok`: el primer pedazo numerado del token, contando los comentarios de antes.
    pub fn start_tok(&self, token: &Token) -> usize {
        token
            .before
            .iter()
            .copied()
            .find(|tok| self.tok(*tok).index.is_some())
            .unwrap_or(token.tok)
    }

    pub fn end_tok(&self, token: &Token) -> usize {
        token
            .after
            .iter()
            .rev()
            .copied()
            .find(|tok| self.tok(*tok).index.is_some())
            .unwrap_or(token.tok)
    }

    // El token cuyo tramo (con sus comentarios) contiene la posición.
    pub fn token_at(&self, position: usize) -> Option<usize> {
        let candidate = self.token_spans.partition_point(|(start, _)| *start <= position);
        let index = candidate.checked_sub(1)?;
        let (_, upper) = self.token_spans.get(index).copied()?;
        (position <= upper).then_some(index)
    }

    // Los tokens que tocan el rango `[start, end)` del texto, como rango de índices de pedazos.
    pub fn character_range_to_token_range(&self, start: usize, end: usize) -> Option<(usize, usize)> {
        let end = end.max(start.saturating_add(1));
        let enclosed: Vec<usize> = self
            .token_spans
            .iter()
            .enumerate()
            .filter(|(_, (span_start, span_upper))| *span_start < end && *span_upper >= start)
            .map(|(index, _)| index)
            .collect();
        let first = *enclosed.first()?;
        let last = *enclosed.last()?;
        let first_index = self.token_tok(first).index?;
        let last_index = self.token_tok(last).index?;
        Some((first_index, last_index.saturating_add(1)))
    }

    pub fn toks_before(&self, token: usize) -> &[usize] {
        self.tokens.get(token).map_or(&[], |each| each.before.as_slice())
    }

    pub fn toks_after(&self, token: usize) -> &[usize] {
        self.tokens.get(token).map_or(&[], |each| each.after.as_slice())
    }

    // La columna del pedazo que empieza en la posición.
    pub fn column_at(&self, position: usize) -> Option<usize> {
        let index = self.toks.partition_point(|tok| tok.position < position);
        self.toks
            .get(index)
            .filter(|tok| tok.position == position)
            .map(|tok| tok.column)
    }

    // Línea (desde 0) de una posición del texto.
    pub fn line_number(&self, position: usize) -> usize {
        self.line_starts
            .partition_point(|start| *start <= position)
            .saturating_sub(1)
    }
}

fn add_to_ranges(ranges: &mut Vec<Option<(usize, usize)>>, line: usize, index: usize) {
    if ranges.len() <= line {
        ranges.resize(line.saturating_add(1), None);
    }
    if let Some(range) = ranges.get_mut(line) {
        let lower = range.map_or(index, |(lower, _)| lower);
        *range = Some((lower, index.saturating_add(1)));
    }
}

fn compute_ranges(toks: &[Tok]) -> Vec<Option<(usize, usize)>> {
    let mut ranges = Vec::new();
    let mut line = 0_usize;
    for tok in toks {
        let first_line = line;
        line = line.saturating_add(count_newlines(&tok.text));
        if let Some(index) = tok.index {
            for each_line in first_line..=line {
                add_to_ranges(&mut ranges, each_line, index);
            }
        }
    }
    ranges
}

fn update_column(column: usize, text: &str) -> usize {
    let starts = line_starts(text);
    match starts.last().copied() {
        Some(last) if last > 0 => utf16_len(text.get(last..).unwrap_or_default()),
        _ => column.saturating_add(utf16_len(text)),
    }
}

struct TokBuilder {
    toks: Vec<Tok>,
    next_index: usize,
    position: usize,
    column: usize,
}

impl TokBuilder {
    fn push(&mut self, text: &str, kind: RawKind) {
        let is_token = matches!(kind, RawKind::Word | RawKind::Operator);
        let index = (kind != RawKind::Whitespace).then(|| {
            let index = self.next_index;
            self.next_index = self.next_index.saturating_add(1);
            index
        });
        self.toks.push(Tok {
            index,
            text: text.to_owned(),
            position: self.position,
            column: self.column,
            is_token,
        });
        self.position = self.position.saturating_add(text.len());
        self.column = update_column(self.column, text);
    }
}

fn whitespace_pieces(text: &str) -> Vec<&str> {
    let mut pieces = Vec::new();
    for line in split_lines(text) {
        let newline_length = ends_with_newline(line);
        if newline_length > 0 {
            let split = line.len().saturating_sub(newline_length);
            let (spaces, newline) = line.split_at(split);
            if !spaces.is_empty() {
                pieces.push(spaces);
            }
            pieces.push(newline);
        } else if !line.is_empty() {
            pieces.push(line);
        }
    }
    pieces
}

// `JavaInput.buildToks`: los operadores de varios caracteres se parten en uno por carácter, y los
// espacios, en un pedazo por tramo y otro por salto de línea.
fn build_toks(text: &str) -> Result<Vec<Tok>, LexError> {
    let mut builder = TokBuilder {
        toks: Vec::new(),
        next_index: 0,
        position: 0,
        column: 0,
    };
    for raw in raw_tokens(text)? {
        let piece = text.get(raw.start..raw.end).unwrap_or_default();
        match raw.kind {
            RawKind::Whitespace => {
                for each in whitespace_pieces(piece) {
                    builder.push(each, RawKind::Whitespace);
                }
            }
            RawKind::Comment => builder.push(piece, RawKind::Comment),
            RawKind::Word => builder.push(piece, RawKind::Word),
            RawKind::Operator => {
                for (offset, character) in piece.char_indices() {
                    let end = offset.saturating_add(character.len_utf8());
                    builder.push(piece.get(offset..end).unwrap_or_default(), RawKind::Operator);
                }
            }
        }
    }
    let end_of_file_index = builder.next_index;
    builder.toks.push(Tok {
        index: Some(end_of_file_index),
        text: String::new(),
        position: builder.position,
        column: builder.column,
        is_token: true,
    });
    Ok(builder.toks)
}
