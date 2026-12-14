use std::ops::Range;
use std::rc::Rc;

pub type NodeId = usize;

// El valor de un campo de un nodo de ESTree: otro nodo, una lista (con huecos, como los de
// `[a, , b]`), un booleano o un texto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Node(NodeId),
    List(Vec<Option<NodeId>>),
    Flag(bool),
    Text(Rc<str>),
}

// Un nodo con la forma de ESTree (la de Babel): su tipo, dónde está en el fuente y sus campos, que
// se leen por nombre como en el printer de Prettier (`node.callee`, `node.arguments`).
#[derive(Debug, Clone)]
pub struct Node {
    pub kind: &'static str,
    pub range: Range<usize>,
    pub fields: Vec<(&'static str, Value)>,
}

#[derive(Debug, Default)]
pub struct Ast {
    pub nodes: Vec<Node>,
}

impl Ast {
    pub fn add(&mut self, node: Node) -> NodeId {
        self.nodes.push(node);
        self.nodes.len().saturating_sub(1)
    }

    pub fn range(&self, id: NodeId) -> Range<usize> {
        self.nodes.get(id).map_or(0..0, |node| node.range.clone())
    }

    pub fn kind(&self, id: NodeId) -> &'static str {
        self.nodes.get(id).map_or("", |node| node.kind)
    }

    fn field(&self, id: NodeId, name: &str) -> Option<&Value> {
        self.nodes
            .get(id)?
            .fields
            .iter()
            .find(|(field, _)| *field == name)
            .map(|(_, value)| value)
    }

    pub fn child(&self, id: NodeId, name: &str) -> Option<NodeId> {
        match self.field(id, name)? {
            Value::Node(child) => Some(*child),
            Value::List(_) | Value::Flag(_) | Value::Text(_) => None,
        }
    }

    pub fn list(&self, id: NodeId, name: &str) -> Vec<Option<NodeId>> {
        match self.field(id, name) {
            Some(Value::List(items)) => items.clone(),
            Some(Value::Node(_) | Value::Flag(_) | Value::Text(_)) | None => Vec::new(),
        }
    }

    pub fn flag(&self, id: NodeId, name: &str) -> bool {
        matches!(self.field(id, name), Some(Value::Flag(true)))
    }

    pub fn text(&self, id: NodeId, name: &str) -> Option<&str> {
        match self.field(id, name)? {
            Value::Text(text) => Some(text),
            Value::Node(_) | Value::List(_) | Value::Flag(_) => None,
        }
    }

    // El árbol en una línea, `(Tipo campo=(...) ...)`, para los tests.
    pub fn describe(&self, id: NodeId) -> String {
        let mut out = String::new();
        self.describe_into(id, &mut out);
        out
    }

    fn describe_list(&self, items: &[Option<NodeId>], out: &mut String) {
        out.push('[');
        for (position, item) in items.iter().enumerate() {
            if position > 0 {
                out.push(' ');
            }
            match item {
                Some(child) => self.describe_into(*child, out),
                None => out.push('_'),
            }
        }
        out.push(']');
    }

    fn describe_into(&self, id: NodeId, out: &mut String) {
        let Some(node) = self.nodes.get(id) else {
            return;
        };
        out.push('(');
        out.push_str(node.kind);
        for (name, value) in &node.fields {
            out.push(' ');
            out.push_str(name);
            out.push('=');
            match value {
                Value::Node(child) => self.describe_into(*child, out),
                Value::List(items) => self.describe_list(items, out),
                Value::Flag(flag) => out.push_str(if *flag { "true" } else { "false" }),
                Value::Text(text) => {
                    out.push('"');
                    out.push_str(text);
                    out.push('"');
                }
            }
        }
        out.push(')');
    }
}
