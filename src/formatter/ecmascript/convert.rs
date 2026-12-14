use std::rc::Rc;

use tree_sitter::Node as SyntaxNode;

use super::ast::{Ast, Node, NodeId, Value};

const LOGICAL_OPERATORS: [&str; 3] = ["&&", "||", "??"];
const DIRECTIVE_PROLOGUE: [&str; 2] = ["program", "statement_block"];

// Lo que el conversor todavía no sabe pasar a ESTree: el archivo queda como está.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsupported {
    pub position: usize,
    pub kind: String,
}

type Converted = Result<NodeId, Unsupported>;

fn named_children(node: SyntaxNode<'_>) -> Vec<SyntaxNode<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| !child.is_extra())
        .collect()
}

fn unsupported(node: SyntaxNode<'_>) -> Unsupported {
    Unsupported {
        position: node.start_byte(),
        kind: node.kind().to_owned(),
    }
}

// Arma el AST de ESTree (con los nombres de Babel) desde el árbol de tree-sitter-javascript.
pub struct Converter<'source> {
    pub source: &'source str,
    pub ast: Ast,
}

impl Converter<'_> {
    fn text(&self, node: SyntaxNode<'_>) -> &str {
        self.source.get(node.byte_range()).unwrap_or_default()
    }

    fn add(
        &mut self,
        kind: &'static str,
        node: SyntaxNode<'_>,
        fields: Vec<(&'static str, Value)>,
    ) -> NodeId {
        self.ast.add(Node {
            kind,
            range: node.byte_range(),
            fields,
        })
    }

    fn required(&mut self, node: SyntaxNode<'_>, field: &str) -> Result<Value, Unsupported> {
        let child = node.child_by_field_name(field).ok_or_else(|| unsupported(node))?;
        Ok(Value::Node(self.expression(child)?))
    }

    fn list(&mut self, nodes: Vec<SyntaxNode<'_>>) -> Result<Value, Unsupported> {
        let mut items = Vec::with_capacity(nodes.len());
        for node in nodes {
            items.push(Some(self.expression(node)?));
        }
        Ok(Value::List(items))
    }

    fn text_value(&self, node: SyntaxNode<'_>) -> Value {
        Value::Text(Rc::from(self.text(node)))
    }

    // `"use strict";` al principio de un programa o de un cuerpo de función es una directiva.
    fn is_directive(node: SyntaxNode<'_>, previous_are_directives: bool) -> bool {
        previous_are_directives
            && node.kind() == "expression_statement"
            && node
                .parent()
                .is_some_and(|parent| DIRECTIVE_PROLOGUE.contains(&parent.kind()))
            && named_children(node)
                .first()
                .is_some_and(|child| child.kind() == "string")
            && named_children(node).len() == 1
    }

    pub fn program(&mut self, root: SyntaxNode<'_>) -> Converted {
        let mut directives = Vec::new();
        let mut body = Vec::new();
        for child in named_children(root) {
            if Self::is_directive(child, body.is_empty()) {
                let literal = named_children(child)
                    .first()
                    .copied()
                    .ok_or_else(|| unsupported(child))?;
                let value = self.text_value(literal);
                let directive_literal = self.add("DirectiveLiteral", literal, vec![("raw", value)]);
                directives.push(Some(self.add(
                    "Directive",
                    child,
                    vec![("value", Value::Node(directive_literal))],
                )));
            } else {
                body.push(Some(self.statement(child)?));
            }
        }
        Ok(self.add(
            "Program",
            root,
            vec![
                ("directives", Value::List(directives)),
                ("body", Value::List(body)),
            ],
        ))
    }

    fn statement(&mut self, node: SyntaxNode<'_>) -> Converted {
        match node.kind() {
            "expression_statement" => {
                let expression = named_children(node)
                    .first()
                    .copied()
                    .ok_or_else(|| unsupported(node))?;
                let value = Value::Node(self.expression(expression)?);
                Ok(self.add("ExpressionStatement", node, vec![("expression", value)]))
            }
            "lexical_declaration" | "variable_declaration" => self.variable_declaration(node),
            "empty_statement" => Ok(self.add("EmptyStatement", node, Vec::new())),
            _ => Err(unsupported(node)),
        }
    }

    fn variable_declaration(&mut self, node: SyntaxNode<'_>) -> Converted {
        let kind = node
            .child(0)
            .map_or("var", |keyword| self.text(keyword))
            .to_owned();
        let mut declarations = Vec::new();
        for declarator in named_children(node) {
            let id = self.required(declarator, "name")?;
            let mut fields = vec![("id", id)];
            if let Some(value) = declarator.child_by_field_name("value") {
                fields.push(("init", Value::Node(self.expression(value)?)));
            }
            declarations.push(Some(self.add("VariableDeclarator", declarator, fields)));
        }
        Ok(self.add(
            "VariableDeclaration",
            node,
            vec![
                ("kind", Value::Text(Rc::from(kind))),
                ("declarations", Value::List(declarations)),
            ],
        ))
    }

    fn binary(&mut self, node: SyntaxNode<'_>) -> Converted {
        let operator = node
            .child_by_field_name("operator")
            .ok_or_else(|| unsupported(node))?;
        let operator_text = self.text(operator).to_owned();
        let kind = if LOGICAL_OPERATORS.contains(&operator_text.as_str()) {
            "LogicalExpression"
        } else {
            "BinaryExpression"
        };
        let left = self.required(node, "left")?;
        let right = self.required(node, "right")?;
        Ok(self.add(
            kind,
            node,
            vec![
                ("left", left),
                ("operator", Value::Text(Rc::from(operator_text))),
                ("right", right),
            ],
        ))
    }

    fn member(&mut self, node: SyntaxNode<'_>, computed: bool) -> Converted {
        let object = self.required(node, "object")?;
        let property_field = if computed { "index" } else { "property" };
        let property = self.required(node, property_field)?;
        let optional = node.child_by_field_name("optional_chain").is_some();
        Ok(self.add(
            "MemberExpression",
            node,
            vec![
                ("object", object),
                ("property", property),
                ("computed", Value::Flag(computed)),
                ("optional", Value::Flag(optional)),
            ],
        ))
    }

    fn call(&mut self, node: SyntaxNode<'_>) -> Converted {
        let callee = self.required(node, "function")?;
        let arguments_node = node
            .child_by_field_name("arguments")
            .ok_or_else(|| unsupported(node))?;
        if arguments_node.kind() != "arguments" {
            return Err(unsupported(arguments_node));
        }
        let arguments = self.list(named_children(arguments_node))?;
        let optional = node.child_by_field_name("optional_chain").is_some();
        Ok(self.add(
            "CallExpression",
            node,
            vec![
                ("callee", callee),
                ("arguments", arguments),
                ("optional", Value::Flag(optional)),
            ],
        ))
    }

    fn assignment(&mut self, node: SyntaxNode<'_>) -> Converted {
        let left = self.required(node, "left")?;
        let operator = node
            .child_by_field_name("operator")
            .map_or("=", |operator| self.text(operator))
            .to_owned();
        let right = self.required(node, "right")?;
        Ok(self.add(
            "AssignmentExpression",
            node,
            vec![
                ("left", left),
                ("operator", Value::Text(Rc::from(operator))),
                ("right", right),
            ],
        ))
    }

    // `(x)`: Babel no guarda el paréntesis, sólo `extra.parenthesized` en lo de adentro.
    fn parenthesized(&mut self, node: SyntaxNode<'_>) -> Converted {
        let inner = named_children(node)
            .first()
            .copied()
            .ok_or_else(|| unsupported(node))?;
        let converted = self.expression(inner)?;
        if let Some(converted_node) = self.ast.nodes.get_mut(converted) {
            converted_node.fields.push(("parenthesized", Value::Flag(true)));
        }
        Ok(converted)
    }

    fn leaf(&mut self, kind: &'static str, node: SyntaxNode<'_>, field: &'static str) -> NodeId {
        let value = self.text_value(node);
        self.add(kind, node, vec![(field, value)])
    }

    pub fn expression(&mut self, node: SyntaxNode<'_>) -> Converted {
        match node.kind() {
            "identifier" | "property_identifier" | "shorthand_property_identifier" | "undefined" => {
                Ok(self.leaf("Identifier", node, "name"))
            }
            "number" => Ok(self.leaf("NumericLiteral", node, "raw")),
            "string" => Ok(self.leaf("StringLiteral", node, "raw")),
            "true" | "false" => Ok(self.leaf("BooleanLiteral", node, "raw")),
            "null" => Ok(self.add("NullLiteral", node, Vec::new())),
            "this" => Ok(self.add("ThisExpression", node, Vec::new())),
            "binary_expression" => self.binary(node),
            "member_expression" => self.member(node, false),
            "subscript_expression" => self.member(node, true),
            "call_expression" => self.call(node),
            "assignment_expression" | "augmented_assignment_expression" => self.assignment(node),
            "parenthesized_expression" => self.parenthesized(node),
            _ => Err(unsupported(node)),
        }
    }
}
