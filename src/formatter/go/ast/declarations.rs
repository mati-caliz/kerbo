use super::super::position::Pos;
use super::super::token::Token;
use super::{BasicLit, Block, CommentGroup, Expr, FieldList, FuncType, Ident};

#[derive(Debug, Clone)]
pub struct File {
    pub package: Pos,
    pub name: Ident,
    pub decls: Vec<Decl>,
    pub comments: Vec<CommentGroup>,
}

#[derive(Debug, Clone)]
pub enum Decl {
    Gen(GenDecl),
    Func(Box<FuncDecl>),
}

impl Decl {
    pub fn pos(&self) -> Pos {
        match self {
            Self::Gen(decl) => decl.tok_pos,
            Self::Func(decl) => decl.typ.pos(),
        }
    }

    pub fn end(&self) -> Pos {
        match self {
            Self::Gen(decl) => decl.end(),
            Self::Func(decl) => decl.body.as_ref().map_or_else(|| decl.typ.end(), Block::end),
        }
    }
}

#[derive(Debug, Clone)]
pub struct GenDecl {
    pub tok_pos: Pos,
    pub tok: Token,
    pub lparen: Pos,
    pub specs: Vec<Spec>,
    pub rparen: Pos,
}

impl GenDecl {
    pub fn end(&self) -> Pos {
        if self.rparen.is_valid() {
            return self.rparen.shifted(1);
        }
        self.specs.first().map_or(Pos::NONE, Spec::end)
    }
}

#[derive(Debug, Clone)]
pub struct FuncDecl {
    pub recv: Option<FieldList>,
    pub name: Ident,
    pub typ: FuncType,
    pub body: Option<Block>,
}

#[derive(Debug, Clone)]
pub enum Spec {
    Import(ImportSpec),
    Value(ValueSpec),
    Type(TypeSpec),
}

impl Spec {
    pub fn pos(&self) -> Pos {
        match self {
            Self::Import(spec) => spec.pos(),
            Self::Value(spec) => spec.names.first().map_or(Pos::NONE, |name| name.pos),
            Self::Type(spec) => spec.name.pos,
        }
    }

    pub fn end(&self) -> Pos {
        match self {
            Self::Import(spec) => spec.end(),
            Self::Value(spec) => spec.end(),
            Self::Type(spec) => spec.typ.end(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ImportSpec {
    pub name: Option<Ident>,
    pub path: BasicLit,
    pub end_pos: Pos,
}

impl ImportSpec {
    pub fn pos(&self) -> Pos {
        self.name.as_ref().map_or(self.path.pos, |name| name.pos)
    }

    pub const fn end(&self) -> Pos {
        if self.end_pos.is_valid() {
            self.end_pos
        } else {
            self.path.end
        }
    }
}

#[derive(Debug, Clone)]
pub struct ValueSpec {
    pub names: Vec<Ident>,
    pub typ: Option<Expr>,
    pub values: Vec<Expr>,
    pub comment: Option<usize>,
}

impl ValueSpec {
    pub fn end(&self) -> Pos {
        if let Some(value) = self.values.last() {
            return value.end();
        }
        self.typ
            .as_ref()
            .map_or_else(|| self.names.last().map_or(Pos::NONE, Ident::end), Expr::end)
    }
}

#[derive(Debug, Clone)]
pub struct TypeSpec {
    pub name: Ident,
    pub type_params: Option<FieldList>,
    pub assign: Pos,
    pub typ: Expr,
}

#[cfg(test)]
mod tests {
    use tree_sitter::Parser;

    use super::{Decl, File, Spec};
    use crate::formatter::go::convert;
    use crate::formatter::go::position::{LineTable, Pos};

    const SOURCE: &str = "package p

import (
\t\"fmt\"
\talias \"os\"
)

const (
\tx = iota
\ty
)

var (
\ta, b = 1, 2
\tc    int
)

type T struct{}

var single int

func declared()

func defined() {}
";

    fn converted() -> File {
        let mut parser = Parser::new();
        parser
            .set_language(&tree_sitter_go::LANGUAGE.into())
            .expect("la gramática de Go carga");
        let tree = parser.parse(SOURCE, None).expect("el archivo se parsea");
        let lines = LineTable::new(SOURCE.as_bytes());
        convert::file(tree.root_node(), SOURCE, &lines).expect("el archivo se convierte")
    }

    // La posición justo después de la aparición de `written` número `occurrence` en el archivo.
    fn after(written: &str, occurrence: usize) -> Pos {
        let start = SOURCE
            .match_indices(written)
            .nth(occurrence)
            .map(|(offset, _)| offset)
            .expect("el texto está en el archivo");
        Pos::at(start.saturating_add(written.len()))
    }

    fn spec_ends(decl: &Decl) -> Vec<Pos> {
        let Decl::Gen(decl) = decl else {
            panic!("es una declaración general");
        };
        decl.specs.iter().map(Spec::end).collect()
    }

    #[test]
    fn declarations_end_where_go_ast_says() {
        let file = converted();
        let ends: Vec<Pos> = file.decls.iter().map(Decl::end).collect();
        assert_eq!(
            ends,
            [
                after(")", 0),
                after(")", 1),
                after(")", 2),
                after("struct{}", 0),
                after("single int", 0),
                after("declared()", 0),
                after("{}", 1),
            ]
        );
    }

    #[test]
    fn specs_end_at_their_last_name_type_or_value() {
        let file = converted();
        let [imports, constants, variables, types, ..] = file.decls.as_slice() else {
            panic!("faltan declaraciones");
        };
        assert_eq!(spec_ends(imports), [after("\"fmt\"", 0), after("\"os\"", 0)]);
        assert_eq!(spec_ends(constants), [after("iota", 0), after("\ty", 0)]);
        assert_eq!(spec_ends(variables), [after("1, 2", 0), after("int", 0)]);
        assert_eq!(spec_ends(types), [after("struct{}", 0)]);
        let Decl::Gen(imports) = imports else {
            panic!("es una declaración general");
        };
        let positions: Vec<Pos> = imports.specs.iter().map(Spec::pos).collect();
        assert_eq!(positions, [after("\t\"", 0).back(1), after("alias", 0).back(5)]);
    }
}
