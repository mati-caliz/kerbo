// `Newlines` de gjf: `\r\n`, `\n` y `\r` cuentan como un salto de línea cada uno.

pub const NEWLINES: [&str; 3] = ["\r\n", "\n", "\r"];

pub fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

// Dónde empieza cada línea: siempre 0, y después de cada salto.
pub fn line_starts(text: &str) -> Vec<usize> {
    let bytes = text.as_bytes();
    let mut starts = vec![0];
    let mut index = 0;
    while index < bytes.len() {
        match bytes.get(index) {
            Some(b'\r') => {
                index = index.saturating_add(1);
                if bytes.get(index) == Some(&b'\n') {
                    index = index.saturating_add(1);
                }
                starts.push(index);
            }
            Some(b'\n') => {
                index = index.saturating_add(1);
                starts.push(index);
            }
            Some(_) | None => index = index.saturating_add(1),
        }
    }
    starts
}

pub fn count_newlines(text: &str) -> usize {
    line_starts(text).len().saturating_sub(1)
}

// El comienzo de la segunda línea, si hay más de una.
pub fn first_break(text: &str) -> Option<usize> {
    line_starts(text).get(1).copied()
}

pub fn is_newline(text: &str) -> bool {
    NEWLINES.contains(&text)
}

// Las líneas con su salto al final; la última puede no tenerlo.
pub fn split_lines(text: &str) -> Vec<&str> {
    let starts = line_starts(text);
    let mut lines = Vec::new();
    for (position, start) in starts.iter().enumerate() {
        let end = starts
            .get(position.saturating_add(1))
            .copied()
            .unwrap_or(text.len());
        if *start < text.len() {
            lines.push(text.get(*start..end).unwrap_or_default());
        }
    }
    lines
}

// Largo del salto con que termina la línea, o 0.
pub fn ends_with_newline(line: &str) -> usize {
    NEWLINES
        .iter()
        .find(|newline| line.ends_with(*newline))
        .map_or(0, |newline| newline.len())
}

pub fn has_newline_at(text: &str, position: usize) -> Option<usize> {
    let rest = text.get(position..)?;
    NEWLINES
        .iter()
        .find(|newline| rest.starts_with(*newline))
        .map(|newline| newline.len())
}

pub fn guess_line_separator(text: &str) -> &'static str {
    let bytes = text.as_bytes();
    for (index, byte) in bytes.iter().enumerate() {
        match byte {
            b'\r' if bytes.get(index.saturating_add(1)) == Some(&b'\n') => return "\r\n",
            b'\r' => return "\r",
            b'\n' => return "\n",
            _ => {}
        }
    }
    "\n"
}

// `CharMatcher.whitespace()` de Guava: los espacios de Unicode, incluido el que no corta.
pub const fn is_guava_whitespace(character: char) -> bool {
    matches!(
        character,
        '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{85}' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}' | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
    )
}

// `Character.isWhitespace` de Java, que no cuenta los espacios que no cortan.
pub const fn is_java_whitespace(character: char) -> bool {
    matches!(
        character,
        '\t' | '\n' | '\u{000B}' | '\u{000C}' | '\r' | '\u{001C}'..='\u{001F}' | ' ' | '\u{1680}'
            | '\u{2000}'..='\u{2006}' | '\u{2008}'..='\u{200A}' | '\u{2028}' | '\u{2029}' | '\u{205F}'
            | '\u{3000}'
    )
}

// `String.lines()` de Java: corta en `\n`, `\r` y `\r\n`, sin la línea vacía del final.
pub fn java_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        match bytes.get(index) {
            Some(b'\n') => {
                lines.push(text.get(start..index).unwrap_or_default());
                start = index.saturating_add(1);
            }
            Some(b'\r') => {
                lines.push(text.get(start..index).unwrap_or_default());
                if bytes.get(index.saturating_add(1)) == Some(&b'\n') {
                    index = index.saturating_add(1);
                }
                start = index.saturating_add(1);
            }
            _ => {}
        }
        index = index.saturating_add(1);
    }
    if start < text.len() {
        lines.push(text.get(start..).unwrap_or_default());
    }
    lines
}

// `String.stripIndent()` de Java: saca la sangría común (la última línea cuenta aunque esté en
// blanco) y los espacios del final, y junta las líneas con `\n`.
pub fn strip_indent(text: &str) -> String {
    let lines = java_lines(text);
    let ends_with_terminator = text.ends_with(['\n', '\r']);
    let last_index = lines.len().saturating_sub(1);
    let indentation = |line: &str| {
        line.chars()
            .take_while(|character| is_java_whitespace(*character))
            .count()
    };
    let is_blank = |line: &str| line.chars().all(is_java_whitespace);
    let minimum = if ends_with_terminator {
        0
    } else {
        lines
            .iter()
            .enumerate()
            .filter(|(index, line)| *index == last_index || !is_blank(line))
            .map(|(_, line)| indentation(line))
            .min()
            .unwrap_or_default()
    };
    let mut stripped: Vec<String> = lines
        .iter()
        .map(|line| {
            if is_blank(line) {
                String::new()
            } else {
                let rest: String = line.chars().skip(minimum).collect();
                rest.trim_end_matches(is_java_whitespace).to_owned()
            }
        })
        .collect();
    if ends_with_terminator {
        stripped.push(String::new());
    }
    stripped.join("\n")
}

// `String.trim()` de Java: saca todo lo que vale `' '` o menos.
pub fn java_trim(text: &str) -> &str {
    text.trim_matches(|character: char| character <= ' ')
}
