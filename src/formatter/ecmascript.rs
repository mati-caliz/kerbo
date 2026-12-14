// El formateador de JavaScript y TypeScript, como Prettier. Por ahora el impresor de documentos
// (`printDocToString`) y el AST de ESTree armado desde tree-sitter; se prueban solos hasta que haya
// un printer que los use.
mod ast;
mod convert;
mod doc;

#[cfg(test)]
mod tests;

use tree_sitter::Parser;

use crate::language::Language;
use ast::{Ast, NodeId};
use convert::{Converter, Unsupported};

const NO_GRAMMAR: &str = "gramática";

// El programa en ESTree, o lo primero que el conversor todavía no conoce.
pub fn parse_program(source: &str) -> Result<(Ast, NodeId), Unsupported> {
    let no_tree = || Unsupported {
        position: 0,
        kind: NO_GRAMMAR.to_owned(),
    };
    let mut parser = Parser::new();
    let grammar = Language::JavaScript.grammar().ok_or_else(no_tree)?;
    parser.set_language(&grammar).map_err(|_| no_tree())?;
    let tree = parser.parse(source, None).ok_or_else(no_tree)?;
    let mut converter = Converter {
        source,
        ast: Ast::default(),
    };
    let root = converter.program(tree.root_node())?;
    Ok((converter.ast, root))
}
