use tree_sitter::{Node, Tree};

use super::newlines::{
    guess_line_separator, is_guava_whitespace, is_java_whitespace, java_lines, strip_indent, utf16_len,
};

const TEXT_BLOCK_DELIMITER: &str = "\"\"\"";
const STRING_LITERAL: &str = "string_literal";
const SHORTEST_LINE: usize = 4;
const CONTINUATION: usize = 6;
const FIRST_CONTINUATION_INDENT: usize = 4;
const LATER_CONTINUATION_OUTDENT: usize = 2;
const QUOTES: usize = 2;

// Un reemplazo del texto: desde, hasta y por qué.
type Replacement = (usize, usize, String);

struct Reflower<'source> {
    input: &'source str,
    column_limit: usize,
    separator: &'static str,
}

fn is_plus(node: Node<'_>, source: &str) -> bool {
    node.kind() == "binary_expression"
        && node
            .child_by_field_name("operator")
            .and_then(|operator| source.get(operator.byte_range()))
            == Some("+")
}

fn is_member_select_target(literal: Node<'_>) -> bool {
    literal.parent().is_some_and(|parent| {
        matches!(parent.kind(), "method_invocation" | "field_access")
            && parent.child_by_field_name("object") == Some(literal)
    })
}

impl Reflower<'_> {
    fn text(&self, start: usize, end: usize) -> &str {
        self.input.get(start..end).unwrap_or_default()
    }

    fn line_start(&self, position: usize) -> usize {
        self.text(0, position)
            .rfind(['\n', '\r'])
            .map_or(0, |index| index.saturating_add(1))
    }

    fn visual_column(&self, position: usize) -> usize {
        utf16_len(self.text(self.line_start(position), position))
    }

    fn line_end(&self, position: usize) -> usize {
        self.text(position, self.input.len())
            .find(['\n', '\r'])
            .map_or(self.input.len(), |offset| position.saturating_add(offset))
    }

    // `LongStringsAndTextBlockScanner`: los text blocks y las cadenas cuya línea pasa del ancho.
    fn literals<'tree>(&self, tree: &'tree Tree) -> (Vec<Node<'tree>>, Vec<Node<'tree>>) {
        let mut long_strings = Vec::new();
        let mut text_blocks = Vec::new();
        let mut pending = vec![tree.root_node()];
        while let Some(node) = pending.pop() {
            if node.kind() != STRING_LITERAL {
                let mut cursor = node.walk();
                pending.extend(node.children(&mut cursor));
            } else if self.is_text_block(node) {
                text_blocks.push(node);
            } else if self.is_long(node) {
                long_strings.push(node);
            }
        }
        long_strings.sort_by_key(Node::start_byte);
        text_blocks.sort_by_key(Node::start_byte);
        (long_strings, text_blocks)
    }

    fn is_text_block(&self, literal: Node<'_>) -> bool {
        self.text(literal.start_byte(), literal.end_byte())
            .starts_with(TEXT_BLOCK_DELIMITER)
    }

    fn is_long(&self, literal: Node<'_>) -> bool {
        !is_member_select_target(literal)
            && self.visual_column(self.line_end(literal.end_byte())) > self.column_limit
    }

    // La última línea de un text block: lo que haya antes de `"""` queda en su línea, cortado con
    // `\`, y las comillas van con la sangría del bloque.
    fn close_text_block(&self, trimmed: &str, prefix: &str, output: &mut String) {
        let without_delimiter = trimmed
            .strip_suffix(TEXT_BLOCK_DELIMITER)
            .unwrap_or(trimmed)
            .trim_end_matches(is_java_whitespace);
        if !without_delimiter
            .trim_start_matches(is_java_whitespace)
            .is_empty()
        {
            output.push_str(without_delimiter);
            output.push('\\');
            output.push_str(self.separator);
            output.push_str(prefix);
        }
        output.push_str(TEXT_BLOCK_DELIMITER);
    }

    // `indentTextBlocks`: el contenido de un text block, con la sangría de la línea donde abre.
    fn indent_text_block(&self, block: Node<'_>) -> Replacement {
        let start = self.line_start(block.start_byte());
        let end = block.end_byte();
        let text = self.text(start, end);
        let leading = text
            .find(|character| !is_guava_whitespace(character))
            .unwrap_or(text.len());
        let initial_lines = java_lines(text);
        let skipped: Vec<&str> = initial_lines.iter().skip(1).copied().collect();
        let stripped = strip_indent(&skipped.join(self.separator));
        let lines = java_lines(&stripped);
        let trailing_length = |line: &str| utf16_len(line.trim_end_matches(is_java_whitespace));
        let deindent = initial_lines.last().map(|line| trailing_length(line))
            == lines.last().map(|line| trailing_length(line));
        let prefix = if deindent {
            String::new()
        } else {
            " ".repeat(self.visual_column(start.saturating_add(leading)))
        };
        let first = initial_lines.first().copied().unwrap_or_default();
        let mut output = format!("{prefix}{}", first.trim_start_matches(is_java_whitespace));
        let last_index = lines.len().saturating_sub(1);
        for (index, line) in lines.iter().enumerate() {
            let trimmed = line.trim_end_matches(is_java_whitespace);
            output.push_str(self.separator);
            if !trimmed.is_empty() {
                output.push_str(&prefix);
            }
            if index == last_index {
                self.close_text_block(trimmed, &prefix, &mut output);
            } else {
                output.push_str(line);
            }
        }
        (start, end, output)
    }

    fn no_comments(&self, one: Node<'_>, two: Node<'_>) -> bool {
        self.text(one.end_byte(), two.start_byte())
            .chars()
            .all(|character| is_guava_whitespace(character) || character == '"' || character == '+')
    }

    // `flatten`: las cadenas seguidas de la concatenación que contiene a la larga, y si es la
    // primera de la cadena.
    fn flatten<'tree>(&self, literal: Node<'tree>) -> (Vec<Node<'tree>>, bool) {
        let mut enclosing = literal;
        while let Some(parent) = enclosing.parent().filter(|parent| is_plus(*parent, self.input)) {
            enclosing = parent;
        }
        let mut flat = Vec::new();
        let mut todo = vec![enclosing];
        while let Some(first) = todo.pop() {
            if is_plus(first, self.input) {
                todo.extend(first.child_by_field_name("right"));
                todo.extend(first.child_by_field_name("left"));
            } else {
                flat.push(first);
            }
        }
        let index = flat.iter().position(|node| *node == literal).unwrap_or_default();
        let is_string = |node: Option<&Node<'tree>>| node.is_some_and(|node| node.kind() == STRING_LITERAL);
        let mut start = index;
        while start > 0 && is_string(flat.get(start.saturating_sub(1))) {
            let (Some(previous), Some(current)) = (flat.get(start.saturating_sub(1)), flat.get(start)) else {
                break;
            };
            if !self.no_comments(*previous, *current) {
                break;
            }
            start = start.saturating_sub(1);
        }
        let mut end = index.saturating_add(1);
        while is_string(flat.get(end)) {
            let (Some(previous), Some(current)) = (flat.get(end.saturating_sub(1)), flat.get(end)) else {
                break;
            };
            if !self.no_comments(*previous, *current) {
                break;
            }
            end = end.saturating_add(1);
        }
        (flat.get(start..end).unwrap_or_default().to_vec(), start == 0)
    }

    fn wrap_long_string(&self, literal: Node<'_>) -> Option<Replacement> {
        let (flat, first) = self.flatten(literal);
        let (head, tail) = (flat.first()?, flat.last()?);
        let start_column = self.visual_column(head.start_byte());
        let end = tail.end_byte();
        let trailing = utf16_len(self.text(end, self.line_end(end)));
        let components = string_components(self.input, &flat);
        let reflowed = reflow(
            &Layout {
                separator: self.separator,
                column_limit: self.column_limit,
                start_column,
                trailing,
            },
            components,
            first,
        );
        Some((head.start_byte(), end, reflowed))
    }
}

const ESCAPE_LENGTH: usize = 2;

fn is_escaped_newline(text: &str) -> bool {
    text.starts_with("\\r") || text.starts_with("\\n")
}

fn char_length_at(text: &str, index: usize) -> usize {
    text.get(index..)
        .and_then(|rest| rest.chars().next())
        .map_or(1, char::len_utf8)
}

// Si en `index` empieza una palabra nueva (un espacio, un `\\t` o, después de los `\\n`
// escapados, lo que sigue), dónde corta la anterior.
fn piece_boundary(text: &str, index: usize) -> Option<usize> {
    let rest = text.get(index..).unwrap_or_default();
    if rest.chars().next().is_some_and(is_guava_whitespace) || rest.starts_with("\\t") {
        return Some(index);
    }
    if !is_escaped_newline(rest) {
        return None;
    }
    let mut end = index;
    while is_escaped_newline(text.get(end..).unwrap_or_default()) {
        end = end.saturating_add(ESCAPE_LENGTH);
    }
    Some(end)
}

// `stringComponents`: el texto de las cadenas, sin comillas, partido en palabras que llevan su
// espacio delante; un `\n` escapado cierra la palabra.
fn string_components(input: &str, literals: &[Node<'_>]) -> Vec<String> {
    let mut result = Vec::new();
    let mut piece = String::new();
    for literal in literals {
        let text = input
            .get(literal.start_byte().saturating_add(1)..literal.end_byte().saturating_sub(1))
            .unwrap_or_default();
        let mut start = 0;
        let mut index = 0;
        while index < text.len() {
            if let Some(boundary) = piece_boundary(text, index) {
                index = boundary;
                piece.push_str(text.get(start..index).unwrap_or_default());
                result.push(std::mem::take(&mut piece));
                start = index;
            }
            index = index.saturating_add(char_length_at(text, index));
        }
        if !piece.is_empty() {
            result.push(std::mem::take(&mut piece));
        }
        if start < text.len() {
            piece.push_str(text.get(start..).unwrap_or_default());
        }
    }
    if !piece.is_empty() {
        result.push(piece);
    }
    result
}

// Dónde va el texto partido: el ancho, la columna donde empieza y lo que queda después (`);`).
struct Layout<'separator> {
    separator: &'separator str,
    column_limit: usize,
    start_column: usize,
    trailing: usize,
}

fn total_length_at_most(words: &[String], limit: isize) -> bool {
    let mut total: isize = 0;
    for word in words {
        total = total.saturating_add(signed(utf16_len(word)));
        if total > limit {
            return false;
        }
    }
    true
}

fn signed(value: usize) -> isize {
    isize::try_from(value).unwrap_or(isize::MAX)
}

// `reflow`: reparte las palabras en líneas del ancho disponible, unidas con `" + "`.
fn reflow(layout: &Layout<'_>, components: Vec<String>, first_in_chain: bool) -> String {
    let mut width = signed(layout.column_limit)
        .saturating_sub(signed(layout.start_column))
        .saturating_sub(signed(QUOTES));
    let mut words = components.into_iter().peekable();
    let mut lines = Vec::new();
    let mut first = first_in_chain;
    while words.peek().is_some() {
        let remaining: Vec<String> = words.clone().collect();
        if total_length_at_most(&remaining, width) {
            width = width.saturating_sub(signed(layout.trailing));
        }
        let mut length: isize = 0;
        let mut line = String::new();
        while let Some(next) = words.peek() {
            let fits = length.saturating_add(signed(utf16_len(next))) <= width;
            if !(length <= signed(SHORTEST_LINE) || fits) {
                break;
            }
            let Some(word) = words.next() else {
                break;
            };
            length = length.saturating_add(signed(utf16_len(&word)));
            let ends_line = word.ends_with("\\n") || word.ends_with("\\r");
            line.push_str(&word);
            if ends_line {
                break;
            }
        }
        if line.is_empty()
            && let Some(word) = words.next()
        {
            line.push_str(&word);
        }
        lines.push(line);
        if first {
            width = width.saturating_sub(signed(CONTINUATION));
            first = false;
        }
    }
    let indent = if first_in_chain {
        layout.start_column.saturating_add(FIRST_CONTINUATION_INDENT)
    } else {
        layout.start_column.saturating_sub(LATER_CONTINUATION_OUTDENT)
    };
    let joiner = format!("\"{}{}+ \"", layout.separator, " ".repeat(indent));
    format!("\"{}\"", lines.join(&joiner))
}

// `StringWrapper.wrap`: parte las cadenas que pasan del ancho en varias unidas con `+` y
// reacomoda la sangría de los text blocks. Corre sobre la salida ya formateada.
pub fn wrap(tree: &Tree, input: &str, column_limit: usize) -> String {
    let reflower = Reflower {
        input,
        column_limit,
        separator: guess_line_separator(input),
    };
    let (long_strings, text_blocks) = reflower.literals(tree);
    let mut replacements: Vec<Replacement> = text_blocks
        .into_iter()
        .map(|block| reflower.indent_text_block(block))
        .collect();
    for literal in long_strings {
        let Some(replacement) = reflower.wrap_long_string(literal) else {
            continue;
        };
        replacements.retain(|(start, end, _)| *end <= replacement.0 || *start >= replacement.1);
        replacements.push(replacement);
    }
    replacements.sort_by_key(|(start, _, _)| *start);
    let mut result = input.to_owned();
    for (start, end, text) in replacements.into_iter().rev() {
        result.replace_range(start..end, &text);
    }
    result
}
