mod annotated_types;
mod arguments;
mod arrays;
mod declarations;
mod dot;
mod dot_prefix;
mod enums;
mod expressions;
mod lambdas;
mod loops;
mod members;
mod methods;
mod modifiers;
mod modules;
mod patterns;
mod records;
mod statements;
mod switches;
mod text_blocks;
mod try_statement;
mod type_names;
mod types;

pub use declarations::visit_compilation_unit;

use std::collections::HashSet;

use tree_sitter::Node;

use super::doc::Indent;
use super::ops::{Mismatch, OpsBuilder, TokenOptions};
use super::output::BlankLineWanted;

pub const ZERO: Indent = Indent::Const(0);
pub const PLUS_TWO: Indent = Indent::Const(2);
pub const PLUS_FOUR: Indent = Indent::Const(4);
pub const MINUS_TWO: Indent = Indent::Const(-2);
pub const MINUS_FOUR: Indent = Indent::Const(-4);
const SEMICOLON: &str = ";";
const TEXT_BLOCK: &str = "\"\"\"";
const PLAIN_BLOCK: statements::BlockOptions = statements::BlockOptions {
    collapse_empty: false,
    leading: statements::BlankLines::Remove,
    trailing: statements::BlankLines::Remove,
};

pub fn named_children(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| !child.is_extra())
        .collect()
}

pub fn child_of_kind<'tree>(node: Node<'tree>, kind: &str) -> Option<Node<'tree>> {
    named_children(node)
        .into_iter()
        .find(|child| child.kind() == kind)
}

// Por qué el recorrido no pudo seguir: generó un token que no está en el fuente, o encontró
// sintaxis que todavía no se portó.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    Mismatch(usize),
    Unsupported { position: usize, syntax: String },
}

impl From<Mismatch> for Failure {
    fn from(mismatch: Mismatch) -> Self {
        Self::Mismatch(mismatch.position)
    }
}

pub type Visited = Result<(), Failure>;

// `JavaInputAstVisitor` de gjf, sobre el árbol de tree-sitter-java.
pub struct Visitor<'tree> {
    pub builder: OpsBuilder<'tree>,
    pub source: &'tree str,
    pub in_expression: Vec<bool>,
    pub type_annotation_simple_names: HashSet<String>,
    pub markdown_javadoc_positions: HashSet<usize>,
}

impl<'tree> Visitor<'tree> {
    pub fn new(builder: OpsBuilder<'tree>, source: &'tree str) -> Self {
        Self {
            builder,
            source,
            in_expression: vec![false],
            type_annotation_simple_names: HashSet::new(),
            markdown_javadoc_positions: HashSet::new(),
        }
    }

    pub fn text(&self, node: Node<'_>) -> &'tree str {
        self.source.get(node.byte_range()).unwrap_or_default()
    }

    pub fn unsupported(node: Node<'_>) -> Failure {
        Failure::Unsupported {
            position: node.start_byte(),
            syntax: node.kind().to_owned(),
        }
    }

    pub fn token(&mut self, text: &str) -> Visited {
        Ok(self.builder.token(text)?)
    }

    pub fn token_indented(&mut self, text: &str, plus_indent_comments_before: Indent) -> Visited {
        Ok(self.builder.token_with(
            text,
            TokenOptions {
                plus_indent_comments_before,
                break_and_indent_trailing_comment: None,
            },
        )?)
    }

    pub fn token_break_trailing_comment(&mut self, text: &str, indent: Indent) -> Visited {
        Ok(self.builder.token_with(
            text,
            TokenOptions {
                plus_indent_comments_before: Indent::ZERO,
                break_and_indent_trailing_comment: Some(indent),
            },
        )?)
    }

    pub fn sync(&mut self, node: Node<'_>) -> Visited {
        Ok(self.builder.sync(node.start_byte())?)
    }

    pub fn peek_is(&self, text: &str) -> bool {
        self.builder.peek_token(0) == Some(text)
    }

    // `recordMarkdownJavadocPosition`: un javadoc `///` de una declaración no se reescribe como los
    // demás comentarios `//`.
    pub fn record_markdown_javadoc(&mut self, node: Node<'_>) {
        let input = self.builder.input;
        let Some(token) = input.token_at(node.start_byte()) else {
            return;
        };
        let javadoc = input
            .toks_before(token)
            .iter()
            .rev()
            .map(|tok| input.tok(*tok))
            .find(|tok| tok.text.starts_with("/**") || tok.text.starts_with("///"));
        if let Some(tok) = javadoc
            && tok.text.starts_with("///")
        {
            self.markdown_javadoc_positions.insert(tok.position);
        }
    }

    pub fn mark_for_partial_format(&mut self) {
        if !self.in_expression.last().copied().unwrap_or(false) {
            self.builder.mark_for_partial_format();
        }
    }

    pub fn blank_line_wanted(&mut self, wanted: BlankLineWanted) {
        self.builder.blank_line_wanted(wanted);
    }

    // `dropEmptyDeclarations`: los `;` sueltos quedan cada uno en su línea.
    pub fn drop_empty_declarations(&mut self) -> Visited {
        while self.peek_is(SEMICOLON) {
            self.builder.forced_break();
            self.mark_for_partial_format();
            self.token(SEMICOLON)?;
        }
        Ok(())
    }

    // `scan`: cada nodo se formatea según su tipo, y tiene que dejar cerrados los niveles que abrió.
    pub fn scan(&mut self, node: Node<'tree>) -> Visited {
        let is_expression = is_expression_kind(node.kind());
        let enclosing = self.in_expression.last().copied().unwrap_or(false);
        self.in_expression.push(is_expression || enclosing);
        let depth = self.builder.depth;
        let result = self.dispatch(node);
        self.in_expression.pop();
        result?;
        if self.builder.depth == depth {
            Ok(())
        } else {
            Err(Failure::Mismatch(node.start_byte()))
        }
    }

    fn dispatch(&mut self, node: Node<'tree>) -> Visited {
        self.dispatch_declaration(node)
            .or_else(|| self.dispatch_statement(node))
            .or_else(|| self.dispatch_expression(node))
            .unwrap_or_else(|| Err(Self::unsupported(node)))
    }

    fn dispatch_declaration(&mut self, node: Node<'tree>) -> Option<Visited> {
        let result = match node.kind() {
            "class_declaration" | "interface_declaration" => {
                declarations::visit_class_declaration(self, node)
            }
            "enum_declaration" => enums::visit_enum_declaration(self, node),
            "record_declaration" => records::visit_record_declaration(self, node),
            "annotation_type_declaration" => records::visit_annotation_type(self, node),
            "method_declaration"
            | "constructor_declaration"
            | "compact_constructor_declaration"
            | "annotation_type_element_declaration" => methods::visit_method(self, node),
            "field_declaration" | "constant_declaration" => {
                let direction = members::field_annotation_direction(child_of_kind(node, "modifiers"));
                members::visit_variables(self, node, members::DeclarationKind::Field, direction)
            }
            "local_variable_declaration" => {
                let direction = members::field_annotation_direction(child_of_kind(node, "modifiers"));
                members::visit_variables(self, node, members::DeclarationKind::None, direction)
            }
            "static_initializer" => self.visit_static_initializer(node),
            "marker_annotation" | "annotation" => modifiers::visit_annotation(self, node),
            "integral_type" | "floating_point_type" | "boolean_type" | "void_type" => {
                types::visit_primitive_type(self, node)
            }
            "generic_type" => types::visit_generic_type(self, node),
            "annotated_type" => annotated_types::visit_annotated_type(self, node),
            "scoped_type_identifier" if annotated_types::has_annotations(node) => {
                annotated_types::visit_annotated_select(self, node)
            }
            "array_type" => types::visit_array_type(self, node),
            "wildcard" => types::visit_wildcard(self, node),
            _ => return None,
        };
        Some(result)
    }

    fn dispatch_statement(&mut self, node: Node<'tree>) -> Option<Visited> {
        let result = match node.kind() {
            "block" => statements::visit_block(self, node, PLAIN_BLOCK),
            "expression_statement" => statements::visit_expression_statement(self, node),
            "return_statement" => statements::visit_return(self, node),
            "throw_statement" => statements::visit_throw(self, node),
            "break_statement" => statements::visit_jump(self, node, "break"),
            "continue_statement" => statements::visit_jump(self, node, "continue"),
            "if_statement" => statements::visit_if(self, node),
            "while_statement" => loops::visit_while(self, node),
            "do_statement" => loops::visit_do(self, node),
            "for_statement" => loops::visit_for(self, node),
            "enhanced_for_statement" => loops::visit_enhanced_for(self, node),
            "labeled_statement" => statements::visit_labeled(self, node),
            "synchronized_statement" => statements::visit_synchronized(self, node),
            "assert_statement" => statements::visit_assert(self, node),
            "switch_expression" => switches::visit_switch(self, node),
            "yield_statement" => switches::visit_yield(self, node),
            "try_statement" | "try_with_resources_statement" => try_statement::visit_try(self, node),
            "explicit_constructor_invocation" => {
                expressions::visit_explicit_constructor_invocation(self, node)
            }
            ";" => self.sync(node).and_then(|()| self.drop_empty_declarations()),
            _ => return None,
        };
        Some(result)
    }

    fn dispatch_expression(&mut self, node: Node<'tree>) -> Option<Visited> {
        let result = match node.kind() {
            "string_literal" if self.text(node).starts_with(TEXT_BLOCK) => {
                text_blocks::visit_text_block(self, node)
            }
            "identifier"
            | "type_identifier"
            | "this"
            | "super"
            | "string_literal"
            | "character_literal"
            | "decimal_integer_literal"
            | "hex_integer_literal"
            | "octal_integer_literal"
            | "binary_integer_literal"
            | "decimal_floating_point_literal"
            | "hex_floating_point_literal"
            | "true"
            | "false"
            | "null_literal" => self.visit_identifier(node),
            "scoped_identifier"
            | "scoped_type_identifier"
            | "field_access"
            | "array_access"
            | "class_literal" => self.sync(node).and_then(|()| dot::visit_dot(self, node)),
            "method_invocation" => expressions::visit_method_invocation(self, node),
            "binary_expression" => expressions::visit_binary(self, node),
            "assignment_expression" => expressions::visit_assignment(self, node),
            "unary_expression" | "update_expression" => expressions::visit_unary(self, node),
            "ternary_expression" => expressions::visit_ternary(self, node),
            "cast_expression" => expressions::visit_cast(self, node),
            "parenthesized_expression" => expressions::visit_parenthesized(self, node),
            "instanceof_expression" => patterns::visit_instanceof(self, node),
            "lambda_expression" => lambdas::visit_lambda(self, node),
            "method_reference" => lambdas::visit_method_reference(self, node),
            "record_pattern" => patterns::visit_record_pattern(self, node),
            "object_creation_expression" => expressions::visit_object_creation(self, node),
            "array_creation_expression" => arrays::visit_array_creation(self, node),
            "array_initializer" | "element_value_array_initializer" => {
                arrays::visit_array_initializer(self, node)
            }
            _ => return None,
        };
        Some(result)
    }

    fn visit_static_initializer(&mut self, node: Node<'tree>) -> Visited {
        self.sync(node)?;
        let block = child_of_kind(node, "block").ok_or_else(|| Self::unsupported(node))?;
        self.token("static")?;
        self.builder.space();
        statements::visit_block(self, block, PLAIN_BLOCK)
    }

    fn visit_identifier(&mut self, node: Node<'tree>) -> Visited {
        self.sync(node)?;
        self.token(self.text(node))
    }

    // `visitName`: un nombre con puntos, `a.b.c`.
    pub fn visit_name(&mut self, node: Node<'tree>) -> Visited {
        self.sync(node)?;
        let mut names = Vec::new();
        let mut current = node;
        while current.kind() == "scoped_identifier" {
            let (Some(scope), Some(name)) = (
                current.child_by_field_name("scope"),
                current.child_by_field_name("name"),
            ) else {
                return Err(Self::unsupported(current));
            };
            names.push(self.text(name));
            current = scope;
        }
        names.push(self.text(current));
        for (position, name) in names.iter().rev().enumerate() {
            if position > 0 {
                self.token(".")?;
            }
            self.token(name)?;
        }
        Ok(())
    }
}

// Los nodos que javac representa como `ExpressionTree`: adentro de uno no se marcan tramos para el
// formateo parcial.
fn is_expression_kind(kind: &str) -> bool {
    matches!(
        kind,
        "assignment_expression"
            | "binary_expression"
            | "instanceof_expression"
            | "lambda_expression"
            | "ternary_expression"
            | "update_expression"
            | "unary_expression"
            | "cast_expression"
            | "switch_expression"
            | "object_creation_expression"
            | "array_creation_expression"
            | "method_invocation"
            | "method_reference"
            | "field_access"
            | "array_access"
            | "parenthesized_expression"
            | "identifier"
            | "scoped_identifier"
            | "this"
            | "super"
            | "class_literal"
            | "decimal_integer_literal"
            | "hex_integer_literal"
            | "octal_integer_literal"
            | "binary_integer_literal"
            | "decimal_floating_point_literal"
            | "hex_floating_point_literal"
            | "true"
            | "false"
            | "character_literal"
            | "string_literal"
            | "null_literal"
            | "array_initializer"
            | "type_identifier"
            | "scoped_type_identifier"
            | "generic_type"
            | "annotated_type"
            | "array_type"
            | "marker_annotation"
            | "annotation"
    )
}
