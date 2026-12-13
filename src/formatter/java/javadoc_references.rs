use std::collections::HashSet;

const REFERENCE_BLOCK_TAGS: [&str; 6] = [
    "@see",
    "@throws",
    "@exception",
    "@serialField",
    "@uses",
    "@provides",
];
const REFERENCE_INLINE_TAGS: [&str; 3] = ["@link", "@linkplain", "@value"];
const LITERAL_INLINE_TAGS: [&str; 2] = ["@code", "@literal"];
const PRIMITIVES: [&str; 9] = [
    "boolean", "byte", "char", "short", "int", "long", "float", "double", "void",
];
const JAVADOC_START: &str = "/**";
const MARKDOWN_START: &str = "///";

// El texto de un javadoc sin `/**`, `*/` ni los `*` y `///` del principio de cada línea.
fn javadoc_body(comment: &str) -> String {
    let inner = comment
        .strip_prefix(JAVADOC_START)
        .map_or(comment, |rest| rest.strip_suffix("*/").unwrap_or(rest));
    inner
        .lines()
        .map(|line| {
            let trimmed = line.trim_start();
            trimmed
                .strip_prefix(MARKDOWN_START)
                .or_else(|| trimmed.strip_prefix('*'))
                .unwrap_or(trimmed)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

// `reference` de `DocCommentParser`: hasta un espacio o `}` fuera de paréntesis.
fn reference_text(text: &str) -> &str {
    let text = text.trim_start();
    let mut depth = 0_usize;
    for (offset, character) in text.char_indices() {
        match character {
            '(' => depth = depth.saturating_add(1),
            ')' => depth = depth.saturating_sub(1),
            '}' if depth == 0 => return text.get(..offset).unwrap_or_default(),
            character if character.is_whitespace() && depth == 0 => {
                return text.get(..offset).unwrap_or_default();
            }
            _ => {}
        }
    }
    text
}

fn is_identifier_start(character: char) -> bool {
    character.is_alphabetic() || character == '_' || character == '$'
}

fn is_identifier_part(character: char) -> bool {
    character.is_alphanumeric() || character == '_' || character == '$'
}

// Lo que javac guarda como `IdentifierTree` en un tipo: el primer nombre de cada nombre con puntos.
fn add_leading_names(type_text: &str, names: &mut HashSet<String>) {
    let mut chars = type_text.char_indices().peekable();
    let mut after_dot = false;
    while let Some((start, character)) = chars.next() {
        if !is_identifier_start(character) {
            after_dot = character == '.';
            continue;
        }
        let mut end = start.saturating_add(character.len_utf8());
        while let Some((offset, next)) = chars.peek().copied() {
            if !is_identifier_part(next) {
                break;
            }
            end = offset.saturating_add(next.len_utf8());
            chars.next();
        }
        let name = type_text.get(start..end).unwrap_or_default();
        if !after_dot && !PRIMITIVES.contains(&name) {
            names.insert(name.to_owned());
        }
        after_dot = false;
    }
}

fn add_reference(reference: &str, names: &mut HashSet<String>) {
    let (qualifier, member) = reference.split_once('#').unwrap_or((reference, ""));
    add_leading_names(qualifier, names);
    if let Some((_, parameters)) = member.split_once('(') {
        add_leading_names(parameters.trim_end_matches(')'), names);
    }
}

fn inline_tags(body: &str, names: &mut HashSet<String>) {
    let mut rest = body;
    while let Some(start) = rest.find("{@") {
        let after = rest.get(start.saturating_add(1)..).unwrap_or_default();
        let tag_end = after
            .find(|character: char| character.is_whitespace() || character == '}')
            .unwrap_or(after.len());
        let tag = after.get(..tag_end).unwrap_or_default();
        let content = after.get(tag_end..).unwrap_or_default();
        if REFERENCE_INLINE_TAGS.contains(&tag) {
            add_reference(reference_text(content), names);
        }
        rest = if LITERAL_INLINE_TAGS.contains(&tag) {
            skip_balanced(content)
        } else {
            content
        };
    }
}

// Saltea el contenido de `{@code ...}`, con sus llaves anidadas.
fn skip_balanced(content: &str) -> &str {
    let mut depth = 1_usize;
    for (offset, character) in content.char_indices() {
        match character {
            '{' => depth = depth.saturating_add(1),
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return content.get(offset..).unwrap_or_default();
                }
            }
            _ => {}
        }
    }
    ""
}

fn block_tags(body: &str, names: &mut HashSet<String>) {
    for line in body.lines() {
        let line = line.trim_start();
        let Some(tag) = line.split_whitespace().next() else {
            continue;
        };
        if !REFERENCE_BLOCK_TAGS.contains(&tag) {
            continue;
        }
        let content = line.get(tag.len()..).unwrap_or_default();
        let reference = reference_text(content);
        if !reference.starts_with(['"', '<']) {
            add_reference(reference, names);
        }
    }
}

// Los nombres que un javadoc usa en `@see`, `@throws`, `{@link}` y demás referencias: un import
// que sólo se usa ahí no se borra.
pub fn javadoc_references(comment: &str, names: &mut HashSet<String>) {
    let body = javadoc_body(comment);
    inline_tags(&body, names);
    block_tags(&body, names);
}

pub fn is_doc_comment(text: &str) -> bool {
    (text.starts_with(JAVADOC_START) && text != "/**/") || text.starts_with(MARKDOWN_START)
}
