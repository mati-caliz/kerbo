mod comment_ops;
mod comments;
mod doc;
mod doc_parts;
mod import_order;
mod input;
mod javadoc;
mod javadoc_references;
mod lexer;
mod modifier_order;
mod newlines;
mod op;
mod ops;
mod output;
mod string_wrapper;
mod tokens;
mod unused_imports;
mod visitor;

use tree_sitter::{Parser, Tree};

use super::{FIRST_LINE, NO_TREE, Unparsable, syntax_error};
use crate::language::Language;
use comments::CommentsHelper;
use doc::{Doc, Layout};
use input::JavaInput;
use newlines::guess_line_separator;
use ops::OpsBuilder;
use output::JavaOutput;
use visitor::{Failure, Visitor};

const MAX_LINE_LENGTH: usize = 100;
const MISMATCH: &str = "un token que el formateador no esperaba";

fn line_at(source: &str, position: usize) -> usize {
    let before = source.get(..position).unwrap_or_default();
    before.matches('\n').count().saturating_add(FIRST_LINE)
}

fn unparsable(source: &str, failure: Failure) -> Unparsable {
    match failure {
        Failure::Mismatch(position) => Unparsable::UnsupportedSyntax {
            line: line_at(source, position),
            syntax: MISMATCH.to_owned(),
        },
        Failure::Unsupported { position, syntax } => Unparsable::UnsupportedSyntax {
            line: line_at(source, position),
            syntax,
        },
    }
}

fn parse(source: &str) -> Result<Tree, Unparsable> {
    let mut parser = Parser::new();
    let grammar = Language::Java.grammar().ok_or(NO_TREE)?;
    parser.set_language(&grammar).map_err(|_| NO_TREE)?;
    let tree = parser.parse(source, None).ok_or(NO_TREE)?;
    if tree.root_node().has_error() {
        return Err(syntax_error(&tree));
    }
    Ok(tree)
}

// Si los javadocs `/**` se reescriben (gjf sin opciones) o quedan como están (`--skip-javadoc-formatting`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Javadoc {
    Format,
    Keep,
}

// Formatea un archivo Java igual que google-java-format sin opciones: reordena los modificadores,
// formatea (con los javadocs), saca los imports que sobran, los ordena y parte las cadenas largas.
pub fn format(source: &str) -> Result<String, Unparsable> {
    let reordered = modifier_order::reorder_modifiers(source);
    let formatted = format_source(&reordered, Javadoc::Format)?;
    let fixed = fix_imports(&formatted)?;
    let tree = parse(&fixed)?;
    Ok(string_wrapper::wrap(&tree, &fixed, MAX_LINE_LENGTH))
}

// `fixImports` de gjf, sobre lo ya formateado: primero los que sobran, después el orden.
fn fix_imports(formatted: &str) -> Result<String, Unparsable> {
    let tree = parse(formatted)?;
    let without_unused = unused_imports::remove_unused_imports(&tree, formatted);
    import_order::reorder_imports(&without_unused).map_err(|error| Unparsable::SeparatedImports {
        line: line_at(&without_unused, error.position),
    })
}

// El formateo de gjf con todos los `--skip-*`: el árbol de tree-sitter se recorre como el de javac
// para armar las mismas operaciones, y de ahí el mismo documento, que se imprime con un port de su
// algoritmo de cortes. Un archivo con sintaxis que todavía no se portó queda como está.
pub fn format_core(source: &str) -> Result<String, Unparsable> {
    format_source(source, Javadoc::Keep)
}

fn format_source(source: &str, javadoc: Javadoc) -> Result<String, Unparsable> {
    let tree = parse(source)?;
    let input = JavaInput::new(source).map_err(|error| Unparsable::SyntaxError {
        line: line_at(source, error.position),
    })?;
    let mut visitor = Visitor::new(OpsBuilder::new(&input), source);
    visitor::visit_compilation_unit(&mut visitor, tree.root_node())
        .map_err(|failure| unparsable(source, failure))?;
    let markdown_javadoc_positions = std::mem::take(&mut visitor.markdown_javadoc_positions);
    let mut builder = visitor.builder;
    builder
        .sync(source.len())
        .and_then(|()| builder.drain())
        .map_err(|mismatch| unparsable(source, Failure::from(mismatch)))?;
    let (ops, marks) = builder.build();
    let mut doc = Doc::build(&input, ops);
    let line_separator = guess_line_separator(source);
    let comments = CommentsHelper {
        line_separator,
        max_line_length: MAX_LINE_LENGTH,
        markdown_javadoc_positions,
        format_javadoc: javadoc == Javadoc::Format,
    };
    doc.compute_breaks(Layout {
        comments: &comments,
        max_width: MAX_LINE_LENGTH,
    });
    let mut output = JavaOutput::new(&input, marks, line_separator);
    doc.write(&mut output);
    output.flush();
    Ok(output.formatted())
}

#[cfg(test)]
mod tests;
