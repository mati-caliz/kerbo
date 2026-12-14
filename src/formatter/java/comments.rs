use std::collections::HashSet;

use super::javadoc::{format_javadoc, format_markdown_javadoc};

use super::input::Tok;
use super::newlines::{is_guava_whitespace, java_trim, split_lines};

const NO_SPACE_PREFIXES: [&str; 2] = ["noinspection", "$NON-NLS-"];
const MOE_PREFIX: &str = "// MOE:";
const MINIMUM_WRAP_INDEX: usize = 2;

// `CommentsHelper.reformatParameterComment`: `/*name=*/` pasa a `/* name= */`.
pub fn reformat_parameter_comment(tok: &Tok) -> Option<String> {
    if !tok.is_slash_star_comment() {
        return None;
    }
    let inner = tok.text.strip_prefix("/*")?.strip_suffix("*/")?;
    let (name, rest) = inner.trim_start().split_once('=')?;
    let name = name.trim_end();
    let identifier = name.strip_suffix("...").unwrap_or(name);
    let mut characters = identifier.chars();
    let first = characters.next()?;
    let is_identifier = (first.is_alphabetic() || first == '_' || first == '$')
        && characters.all(|character| character.is_alphanumeric() || character == '_' || character == '$');
    (is_identifier && rest.trim().is_empty() && !name.contains(char::is_whitespace))
        .then(|| format!("/* {name}= */"))
}

fn trim_guava(text: &str) -> &str {
    text.trim_matches(is_guava_whitespace)
}

fn trim_guava_trailing(text: &str) -> &str {
    text.trim_end_matches(is_guava_whitespace)
}

fn utf16_units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

// Los `//` de más al principio y la falta de espacio después: `//foo` pasa a `// foo`.
fn add_missing_space(line: &str) -> String {
    let slashes = line.chars().take_while(|character| *character == '/').count();
    if slashes < 2 {
        return line.to_owned();
    }
    let rest = line.get(slashes..).unwrap_or_default();
    let Some(next) = rest.chars().next() else {
        return line.to_owned();
    };
    if next.is_whitespace() || next == '/' || NO_SPACE_PREFIXES.iter().any(|prefix| rest.starts_with(prefix))
    {
        return line.to_owned();
    }
    format!("{} {rest}", "/".repeat(slashes))
}

// `JavaCommentsHelper` sin el formateo de javadoc: reacomoda la sangría de un comentario y parte los
// `//` que no entran en el ancho.
#[derive(Debug, Clone)]
pub struct CommentsHelper {
    pub line_separator: &'static str,
    pub max_line_length: usize,
    pub markdown_javadoc_positions: HashSet<usize>,
    pub format_javadoc: bool,
}

impl CommentsHelper {
    pub fn rewrite(&self, tok: &Tok, column: usize) -> String {
        if !tok.is_comment() {
            return tok.text.clone();
        }
        let is_markdown_javadoc = self.markdown_javadoc_positions.contains(&tok.position);
        let javadoc = (self.format_javadoc && tok.is_javadoc_comment()).then(|| {
            if !tok.is_slash_slash_comment() {
                Some(format_javadoc(&tok.text, column, self.max_line_length))
            } else if is_markdown_javadoc {
                Some(format_markdown_javadoc(&tok.text, column, self.max_line_length))
            } else {
                None
            }
        });
        let javadoc = javadoc.flatten();
        let text = javadoc.as_deref().unwrap_or(&tok.text);
        let lines: Vec<&str> = split_lines(text)
            .into_iter()
            .map(|line| {
                if tok.is_slash_slash_comment() {
                    trim_guava(line)
                } else {
                    trim_guava_trailing(line)
                }
            })
            .collect();
        if tok.is_slash_slash_comment() {
            return self.indent_line_comments(&lines, column, is_markdown_javadoc);
        }
        reformat_parameter_comment(tok).unwrap_or_else(|| {
            if javadoc_shaped(&lines) {
                self.indent_javadoc(&lines, column)
            } else {
                self.preserve_indentation(&lines, column)
            }
        })
    }

    fn preserve_indentation(&self, lines: &[&str], column: usize) -> String {
        let start_column = lines
            .iter()
            .skip(1)
            .filter_map(|line| {
                utf16_units(line)
                    .iter()
                    .position(|unit| !is_guava_unit_whitespace(*unit))
            })
            .min();
        let mut builder = String::from(lines.first().copied().unwrap_or_default());
        let indent = " ".repeat(column);
        for line in lines.iter().skip(1) {
            builder.push_str(self.line_separator);
            builder.push_str(&indent);
            let units = utf16_units(line);
            match start_column {
                Some(start) if units.len() >= start => {
                    builder.push_str(&String::from_utf16_lossy(units.get(start..).unwrap_or_default()));
                }
                _ => builder.push_str(line),
            }
        }
        builder
    }

    // Un javadoc `///` queda como está, sin partir ni agregar espacios.
    fn indent_line_comments(&self, lines: &[&str], column: usize, is_markdown_javadoc: bool) -> String {
        let wrapped = if is_markdown_javadoc {
            lines.iter().map(|line| (*line).to_owned()).collect()
        } else {
            self.wrap_line_comments(lines, column)
        };
        let indent = " ".repeat(column);
        let mut builder = String::new();
        for (position, line) in wrapped.iter().enumerate() {
            if position > 0 {
                builder.push_str(self.line_separator);
                builder.push_str(&indent);
            }
            builder.push_str(java_trim(line));
        }
        builder
    }

    // Dónde cortar una línea `//` que no entra: el último espacio antes del ancho.
    fn wrap_index(&self, units: &[u16], column: usize) -> Option<usize> {
        if units.len().saturating_add(column) <= self.max_line_length {
            return None;
        }
        let mut index = self.max_line_length.saturating_sub(column);
        while index >= MINIMUM_WRAP_INDEX
            && units
                .get(index)
                .is_some_and(|unit| !is_guava_unit_whitespace(*unit))
        {
            index = index.saturating_sub(1);
        }
        (index > MINIMUM_WRAP_INDEX).then_some(index)
    }

    fn wrap_line(&self, line: &str, column: usize, result: &mut Vec<String>) {
        let mut line = add_missing_space(line);
        if !line.starts_with(MOE_PREFIX) {
            let mut units = utf16_units(&line);
            while let Some(index) = self.wrap_index(&units, column) {
                result.push(String::from_utf16_lossy(units.get(..index).unwrap_or_default()));
                line = format!(
                    "//{}",
                    String::from_utf16_lossy(units.get(index..).unwrap_or_default())
                );
                units = utf16_units(&line);
            }
        }
        result.push(line);
    }

    fn wrap_line_comments(&self, lines: &[&str], column: usize) -> Vec<String> {
        let mut result = Vec::new();
        for line in lines {
            self.wrap_line(line, column, &mut result);
        }
        result
    }

    fn indent_javadoc(&self, lines: &[&str], column: usize) -> String {
        let indent = " ".repeat(column.saturating_add(1));
        let mut builder = String::from(java_trim(lines.first().copied().unwrap_or_default()));
        for line in lines.iter().skip(1) {
            builder.push_str(self.line_separator);
            builder.push_str(&indent);
            let line = java_trim(line);
            if !line.starts_with('*') {
                builder.push_str("* ");
            }
            builder.push_str(line);
        }
        builder
    }
}

fn is_guava_unit_whitespace(unit: u16) -> bool {
    char::from_u32(u32::from(unit)).is_some_and(is_guava_whitespace)
}

fn javadoc_shaped(lines: &[&str]) -> bool {
    let Some((first, rest)) = lines.split_first() else {
        return false;
    };
    let first = java_trim(first);
    if first.starts_with("/**") {
        return true;
    }
    first.starts_with("/*") && rest.iter().all(|line| java_trim(line).starts_with('*'))
}
