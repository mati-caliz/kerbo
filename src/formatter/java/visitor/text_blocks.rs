use tree_sitter::Node;

use super::{Visited, Visitor};
use crate::formatter::java::doc::Indent;
use crate::formatter::java::newlines::split_lines;

const DEINDENT: Indent = Indent::Const(i32::MIN);

// `Character.isWhitespace` de Java, que no cuenta los espacios que no cortan.
const fn is_java_whitespace(character: char) -> bool {
    matches!(
        character,
        '\t' | '\n' | '\u{000B}' | '\u{000C}' | '\r' | '\u{001C}'..='\u{001F}' | ' ' | '\u{1680}'
            | '\u{2000}'..='\u{2006}' | '\u{2008}'..='\u{200A}' | '\u{2028}' | '\u{2029}' | '\u{205F}'
            | '\u{3000}'
    )
}

fn leading_whitespace(line: &str) -> Option<usize> {
    let content = line.trim_start_matches(is_java_whitespace);
    if content.is_empty() {
        return None;
    }
    let prefix = line
        .get(..line.len().saturating_sub(content.len()))
        .unwrap_or_default();
    Some(prefix.encode_utf16().count())
}

// `stripIndent` saca la sangría común de las líneas con texto (la del cierre cuenta siempre); el
// bloque queda pegado a la columna 0 si esa sangría es cero.
fn is_deindented(text: &str) -> bool {
    let lines: Vec<&str> = split_lines(text)
        .into_iter()
        .map(|line| line.trim_end_matches(['\r', '\n']))
        .skip(1)
        .collect();
    lines.iter().filter_map(|line| leading_whitespace(line)).min() == Some(0)
}

// `visitLiteral` con un text block: va entero como un token y, si en el fuente está pegado a la
// columna 0, con un corte antes que no sangra.
pub fn visit_text_block<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.sync(node)?;
    let text = v.text(node);
    if is_deindented(text) {
        v.builder.break_op("", DEINDENT);
    }
    v.token(text)
}
