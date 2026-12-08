use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::hash_map::Entry;

use std::sync::LazyLock;

use regex::bytes::Regex;
use tree_sitter::{Node, Parser, Tree};

use crate::language::Language;
use crate::profile::{Kinds, Profile};

pub mod fields;
use crate::syntax::fields::NAME_FIELD;

pub const ANONYMOUS_FUNCTION_IDENTITY: &str = "(anónima)";
const PRIMITIVE_MACRO_ALIAS: &[u8] = b"s7r$bang";
static PRIMITIVE_MACRO: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\bstr(?P<bang>\s*!)").ok());
const NAMING_PARENTS: &[&str] = &[
    "type_alias_declaration",
    "variable_declarator",
    "pair",
    "public_field_definition",
    "assignment",
];

const COMMENT_KIND: &str = "comment";

// Los hijos con nombre del nodo, sin los comentarios.
pub fn named_without_comments(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| child.kind() != COMMENT_KIND)
        .collect()
}

// El primer hijo anónimo (una palabra clave o un signo) con ese texto.
pub fn anonymous_child<'tree>(node: Node<'tree>, text: &str) -> Option<Node<'tree>> {
    (0..node.child_count())
        .filter_map(|index| node.child(index))
        .find(|child| !child.is_named() && child.kind() == text)
}

pub fn children_with_fields(node: Node<'_>) -> Vec<(Option<&str>, Node<'_>)> {
    let mut cursor = node.walk();
    let mut children = Vec::new();
    if cursor.goto_first_child() {
        loop {
            children.push((cursor.field_name(), cursor.node()));
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    children
}

pub fn logical_operator<'source>(
    profile: &Profile,
    node: Node<'_>,
    source: &'source [u8],
    operators: Kinds,
) -> Option<&'source str> {
    if !profile.logical.kinds.contains(&node.kind()) {
        return None;
    }
    let operator = node.child_by_field_name("operator")?.utf8_text(source).ok()?;
    operators.contains(&operator).then_some(operator)
}

pub fn parent_skipping_parentheses<'tree>(profile: &Profile, node: Node<'tree>) -> Option<Node<'tree>> {
    let mut parent = node.parent()?;
    while profile.parenthesized.contains(&parent.kind()) {
        parent = parent.parent()?;
    }
    Some(parent)
}

pub fn function_name(node: Node<'_>, source: &[u8]) -> String {
    let own_name = node.child_by_field_name(NAME_FIELD);
    let inherited_name = || {
        node.parent()
            .filter(|parent| NAMING_PARENTS.contains(&parent.kind()))
            .and_then(|parent| {
                parent
                    .child_by_field_name(NAME_FIELD)
                    .or_else(|| parent.child_by_field_name("left"))
            })
    };
    own_name
        .or_else(inherited_name)
        .and_then(|name| name.utf8_text(source).ok())
        .map_or_else(|| ANONYMOUS_FUNCTION_IDENTITY.to_owned(), str::to_owned)
}

pub fn descendants(root: Node<'_>) -> Vec<Node<'_>> {
    let mut found = Vec::new();
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        found.push(node);
        pending.extend(
            (0..node.child_count())
                .rev()
                .filter_map(|index| node.child(index)),
        );
    }
    found
}

// El texto del nodo en el código; vacío si no es UTF-8.
pub fn text<'source>(node: Node<'_>, source: &'source [u8]) -> &'source str {
    node.utf8_text(source).unwrap_or_default()
}

pub fn children(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.children(&mut cursor).collect()
}

pub fn named_children(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).collect()
}

// Las hojas del árbol en orden y, aparte, los comentarios (que no se abren), también en orden.
pub fn leaves_and_comments(root: Node<'_>) -> (Vec<Node<'_>>, Vec<Node<'_>>) {
    let mut leaves = Vec::new();
    let mut comments = Vec::new();
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        if node.kind() == COMMENT_KIND {
            comments.push(node);
            continue;
        }
        if node.child_count() == 0 {
            leaves.push(node);
            continue;
        }
        let mut cursor = node.walk();
        let first_pending = pending.len();
        pending.extend(node.children(&mut cursor));
        pending.get_mut(first_pending..).unwrap_or_default().reverse();
    }
    (leaves, comments)
}

// Los hijos con nombre del hijo que ocupa ese campo; si no hay, ninguno.
pub fn named_children_of<'tree>(node: Node<'tree>, field: &str) -> Vec<Node<'tree>> {
    node.child_by_field_name(field)
        .map(named_children)
        .unwrap_or_default()
}

pub const fn one_based(position: usize) -> usize {
    position.saturating_add(1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SnippetLanguage {
    Python,
    Go,
    Rust,
    TypeScript,
    Tsx,
}

thread_local! {
    static SNIPPET_PARSERS: RefCell<HashMap<SnippetLanguage, Parser>> = RefCell::new(HashMap::new());
}

// Los comentarios candidatos y los argumentos de macros se compilan aparte; crear un parser por
// fragmento costaba más que analizar el archivo entero.
pub fn parse_snippet(language: SnippetLanguage, text: &str) -> Option<Tree> {
    SNIPPET_PARSERS.with(|parsers| {
        let mut parsers = parsers.borrow_mut();
        let parser = match parsers.entry(language) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let mut parser = Parser::new();
                let grammar = match language {
                    SnippetLanguage::Python => tree_sitter_python::LANGUAGE,
                    SnippetLanguage::Go => tree_sitter_go::LANGUAGE,
                    SnippetLanguage::Rust => tree_sitter_rust::LANGUAGE,
                    SnippetLanguage::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT,
                    SnippetLanguage::Tsx => tree_sitter_typescript::LANGUAGE_TSX,
                };
                parser.set_language(&grammar.into()).ok()?;
                entry.insert(parser)
            }
        };
        match language {
            SnippetLanguage::Rust => parser.parse(&*rust_parse_text(text.as_bytes()), None),
            SnippetLanguage::Python
            | SnippetLanguage::Go
            | SnippetLanguage::TypeScript
            | SnippetLanguage::Tsx => parser.parse(text, None),
        }
    })
}

// Cuántos nodos de error o faltantes deja el parser: `kerbo fix` no acepta una vuelta que los aumenta.
pub fn syntax_errors(language: Language, text: &[u8]) -> Option<usize> {
    let mut parser = Parser::new();
    parser.set_language(&language.grammar()?).ok()?;
    let parsed = if language == Language::Rust {
        rust_parse_text(text)
    } else {
        Cow::Borrowed(text)
    };
    let tree = parser.parse(&*parsed, None)?;
    Some(
        descendants(tree.root_node())
            .iter()
            .filter(|node| node.is_error() || node.is_missing())
            .count(),
    )
}

// tree-sitter-rust lee `str![...]` (la macro de snapbox) como un índice sobre el tipo `str` con un
// error en el medio. Para parsear se le cambia el nombre por otro identificador del mismo largo:
// las posiciones no se mueven y el nombre se sigue leyendo del texto original.
pub fn rust_parse_text(text: &[u8]) -> Cow<'_, [u8]> {
    PRIMITIVE_MACRO.as_ref().map_or(Cow::Borrowed(text), |pattern| {
        pattern.replace_all(text, PRIMITIVE_MACRO_ALIAS)
    })
}
