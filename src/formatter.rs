mod document;
#[cfg(test)]
mod ecmascript;
mod go;
mod java;
mod python;

use tree_sitter::{Node, Parser, Tree};

use crate::language::Language;
use crate::syntax::descendants;

pub use go::format as format_go;
pub use java::{format as format_java, format_core as format_java_core};
pub use python::{format as format_python, format_stub as format_python_stub};

const FIRST_LINE: usize = 1;
const NO_TREE: Unparsable = Unparsable::SyntaxError { line: FIRST_LINE };

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unparsable {
    SyntaxError { line: usize },
    ReadsUnlikeGo { line: usize },
    Unsupported { line: usize },
    UnsupportedSyntax { line: usize, syntax: String },
    SeparatedImports { line: usize },
}

fn line_of(node: Node<'_>) -> usize {
    node.start_position().row.saturating_add(FIRST_LINE)
}

fn parse_without_errors(source: &str, language: Language) -> Result<Tree, Unparsable> {
    let mut parser = Parser::new();
    let grammar = language.grammar().ok_or(NO_TREE)?;
    parser.set_language(&grammar).map_err(|_| NO_TREE)?;
    let tree = parser.parse(source, None).ok_or(NO_TREE)?;
    if tree.root_node().has_error() {
        return Err(syntax_error(&tree));
    }
    Ok(tree)
}

fn syntax_error(tree: &Tree) -> Unparsable {
    let broken = descendants(tree.root_node())
        .into_iter()
        .find(|node| node.is_error() || node.is_missing());
    Unparsable::SyntaxError {
        line: broken.map_or(FIRST_LINE, line_of),
    }
}
