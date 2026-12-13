use std::collections::HashSet;

use tree_sitter::{Node, Tree};

use super::javadoc_references::{is_doc_comment, javadoc_references};
use super::newlines::guess_line_separator;

const WILDCARD: &str = "*";
const JAVA_LANG: &str = "java.lang";

const NAMED_DECLARATIONS: [&str; 15] = [
    "class_declaration",
    "interface_declaration",
    "enum_declaration",
    "record_declaration",
    "annotation_type_declaration",
    "method_declaration",
    "constructor_declaration",
    "compact_constructor_declaration",
    "annotation_type_element_declaration",
    "variable_declarator",
    "formal_parameter",
    "catch_formal_parameter",
    "enum_constant",
    "resource",
    "instanceof_expression",
];

const DOCUMENTED_DECLARATIONS: [&str; 15] = [
    "class_declaration",
    "interface_declaration",
    "enum_declaration",
    "record_declaration",
    "annotation_type_declaration",
    "method_declaration",
    "constructor_declaration",
    "compact_constructor_declaration",
    "annotation_type_element_declaration",
    "field_declaration",
    "constant_declaration",
    "local_variable_declaration",
    "enum_constant",
    "module_declaration",
    "package_declaration",
];

fn is_field(parent: Node<'_>, field: &str, node: Node<'_>) -> bool {
    parent.child_by_field_name(field) == Some(node)
}

fn first_named(node: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).find(|child| !child.is_extra())
}

fn last_named(node: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| !child.is_extra())
        .last()
}

// Si javac leería el nombre como `IdentifierTree`: los nombres que se declaran y los que van
// después de un punto no lo son.
fn is_identifier_tree(node: Node<'_>, parent: Node<'_>) -> bool {
    let kind = parent.kind();
    if NAMED_DECLARATIONS.contains(&kind) && is_field(parent, "name", node) {
        return false;
    }
    match kind {
        "field_access" => !is_field(parent, "field", node),
        "method_invocation" => {
            !(is_field(parent, "name", node) && parent.child_by_field_name("object").is_some())
        }
        "scoped_identifier" => !is_field(parent, "name", node),
        "scoped_type_identifier" | "type_parameter" => first_named(parent) == Some(node),
        "method_reference" | "record_pattern_component" | "type_pattern" => {
            last_named(parent) != Some(node) || first_named(parent) == Some(node)
        }
        "lambda_expression" => !is_field(parent, "parameters", node),
        "labeled_statement" | "break_statement" | "continue_statement" | "inferred_parameters" => false,
        _ => true,
    }
}

// Los nombres que javac vería como `IdentifierTree` fuera de los imports, y los de las referencias
// de los javadocs de las declaraciones.
fn used_names(tree: &Tree, source: &str) -> HashSet<String> {
    let mut names = HashSet::new();
    let mut pending = vec![tree.root_node()];
    while let Some(node) = pending.pop() {
        if node.kind() == "import_declaration" {
            continue;
        }
        if DOCUMENTED_DECLARATIONS.contains(&node.kind()) {
            add_javadoc_names(node, source, &mut names);
        }
        if matches!(node.kind(), "identifier" | "type_identifier")
            && node
                .parent()
                .is_some_and(|parent| is_identifier_tree(node, parent))
            && let Some(text) = source.get(node.byte_range())
        {
            names.insert(text.to_owned());
        }
        let mut cursor = node.walk();
        pending.extend(node.children(&mut cursor));
    }
    names
}

// El javadoc de una declaración es el último de los comentarios que la preceden.
fn add_javadoc_names(declaration: Node<'_>, source: &str, names: &mut HashSet<String>) {
    let mut previous = declaration.prev_sibling();
    let mut markdown_lines = Vec::new();
    while let Some(comment) = previous.filter(Node::is_extra) {
        let text = source.get(comment.byte_range()).unwrap_or_default();
        if text.starts_with("///") {
            markdown_lines.push(text);
        } else if !markdown_lines.is_empty() {
            break;
        } else if is_doc_comment(text) {
            javadoc_references(text, names);
            return;
        }
        previous = comment.prev_sibling();
    }
    if !markdown_lines.is_empty() {
        markdown_lines.reverse();
        javadoc_references(&markdown_lines.join("\n"), names);
    }
}

fn dotted_names<'source>(node: Node<'_>, source: &'source str) -> Vec<&'source str> {
    let mut names = Vec::new();
    let mut current = Some(node);
    while let Some(each) = current {
        if each.kind() == "scoped_identifier" {
            names.push(
                each.child_by_field_name("name")
                    .and_then(|name| source.get(name.byte_range()))
                    .unwrap_or_default(),
            );
            current = each.child_by_field_name("scope");
        } else {
            names.push(source.get(each.byte_range()).unwrap_or_default());
            current = None;
        }
    }
    names.reverse();
    names
}

// `isUnused`: lo de `java.lang` y del mismo paquete sobra siempre; un `*` nunca.
fn is_unused(qualifier: &str, simple_name: &str, package: Option<&str>, used: &HashSet<String>) -> bool {
    if qualifier == JAVA_LANG || package == Some(qualifier) {
        return true;
    }
    simple_name != WILDCARD && !used.contains(simple_name)
}

// Lo que ocupa un import: hasta el `;`, los espacios de después y el salto de línea.
fn removal_end(source: &str, import: Node<'_>, separator: &str) -> usize {
    let after = source.get(import.end_byte()..).unwrap_or_default();
    let end = import
        .end_byte()
        .saturating_add(after.len().saturating_sub(after.trim_start_matches(' ').len()));
    let rest = source.get(end..).unwrap_or_default();
    if rest.starts_with(separator) && end.saturating_add(separator.len()) < source.len() {
        end.saturating_add(separator.len())
    } else {
        end
    }
}

fn package_name(root: Node<'_>, source: &str) -> Option<String> {
    let package = first_named(root).filter(|node| node.kind() == "package_declaration")?;
    let mut cursor = package.walk();
    let name = package
        .named_children(&mut cursor)
        .find(|child| matches!(child.kind(), "identifier" | "scoped_identifier"))?;
    Some(dotted_names(name, source).join("."))
}

// `RemoveUnusedImports`: borra los imports cuyo nombre no aparece en el código ni en los javadocs.
pub fn remove_unused_imports(tree: &Tree, source: &str) -> String {
    let root = tree.root_node();
    let used = used_names(tree, source);
    let package = package_name(root, source);
    let separator = guess_line_separator(source);
    let mut removals = Vec::new();
    let mut cursor = root.walk();
    for import in root
        .named_children(&mut cursor)
        .filter(|child| child.kind() == "import_declaration")
    {
        let mut import_cursor = import.walk();
        let Some(name) = import
            .named_children(&mut import_cursor)
            .find(|child| matches!(child.kind(), "identifier" | "scoped_identifier"))
        else {
            continue;
        };
        let mut names = dotted_names(name, source);
        let mut wildcard_cursor = import.walk();
        if import
            .named_children(&mut wildcard_cursor)
            .any(|child| child.kind() == "asterisk")
        {
            names.push(WILDCARD);
        }
        let Some((simple_name, qualifier)) = names.split_last() else {
            continue;
        };
        if is_unused(&qualifier.join("."), simple_name, package.as_deref(), &used) {
            removals.push((import.start_byte(), removal_end(source, import, separator)));
        }
    }
    let mut result = source.to_owned();
    for (start, end) in removals.into_iter().rev() {
        result.replace_range(start..end, "");
    }
    result
}
