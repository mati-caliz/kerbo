use tree_sitter::Parser;

use super::{Visitor, walk_expr, walk_func_type, walk_stmts};
use crate::lint::go::ast::{Decl, Expr, File, IdentId, Stmt, file};

const EVERY_CONSTRUCT: &str = r#"package p

func everything[T any](items []T, rest ...int) (result map[string]int) {
	var (
		declared int = 1
		typed    [3]int
	)
	type pair[K comparable] struct {
		key   K
		value interface{ Value() int }
	}
	ch := make(chan int)
	callback := func(arg *int) {}
	values := []int{1, 2}
	table := map[string]int{"a": 1}
	sized := [...]int{4}
	_ = (values[0] + -declared)
	_ = values[1:2]
	_ = any(table).(map[string]int)
	_ = sized
	_ = typed
	_ = pair[string]{}
	_ = callback
	declared++
	go callback(nil)
	defer callback(nil)
	ch <- declared
	;
outer:
	for index := 0; index < 3; index++ {
		if again := index; again > 1 {
			break outer
		} else {
			continue
		}
	}
	for position, item := range items {
		_, _ = position, item
	}
	for {
		break
	}
	switch init := 1; init {
	case 1, 2:
		goto done
	default:
	}
	switch {
	}
	switch kind := any(rest).(type) {
	case nil:
		_ = kind
	}
	switch prepared := 1; any(prepared).(type) {
	}
	select {
	case received := <-ch:
		_ = received
	case ch <- 1:
	default:
	}
	{
		var fn func(int) (bool, error)
		_ = fn
	}
done:
	return table
}
"#;

#[derive(Default)]
struct Recorder<'ast> {
    names: Vec<IdentId>,
    expressions: usize,
    statements: Vec<&'ast Stmt>,
    descend: bool,
}

impl<'ast> Visitor<'ast> for Recorder<'ast> {
    fn visit_expr(&mut self, _expr: &'ast Expr) -> bool {
        self.expressions = self.expressions.saturating_add(1);
        self.descend
    }

    fn visit_stmt(&mut self, stmt: &'ast Stmt) -> bool {
        self.statements.push(stmt);
        self.descend
    }

    fn visit_name(&mut self, name: IdentId) {
        self.names.push(name);
    }
}

fn converted(source: &str) -> File {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_go::LANGUAGE.into())
        .expect("la gramática de Go carga");
    let tree = parser.parse(source, None).expect("el archivo se parsea");
    file(tree.root_node(), source.as_bytes())
}

fn walk_function<'ast>(converted: &'ast File, recorder: &mut Recorder<'ast>) {
    let Some(Decl::Func(function)) = converted.decls.first() else {
        panic!("el archivo empieza con una función");
    };
    walk_func_type(recorder, &function.typ);
    walk_stmts(recorder, function.body.as_deref().unwrap_or_default());
}

fn visited_names(converted: &File, recorder: &Recorder<'_>) -> Vec<String> {
    let mut names: Vec<String> = recorder
        .names
        .iter()
        .map(|id| converted.name(*id).to_owned())
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

#[test]
fn reaches_every_name_of_every_construct() {
    let converted = converted(EVERY_CONSTRUCT);
    let mut recorder = Recorder {
        descend: true,
        ..Recorder::default()
    };
    walk_function(&converted, &mut recorder);
    let names = visited_names(&converted, &recorder);
    for expected in [
        "T", "items", "rest", "result", "declared", "typed", "pair", "K", "key", "value", "Value", "outer",
        "done", "arg", "fn",
    ] {
        assert!(
            names.iter().any(|name| name == expected),
            "falta {expected} en {names:?}"
        );
    }
    assert!(recorder.expressions > recorder.statements.len());
}

#[test]
fn a_visitor_that_declines_does_not_go_inside() {
    let converted = converted(EVERY_CONSTRUCT);
    let mut recorder = Recorder::default();
    walk_function(&converted, &mut recorder);
    let Some(Decl::Func(function)) = converted.decls.first() else {
        panic!("el archivo empieza con una función");
    };
    assert_eq!(
        recorder.statements.len(),
        function.body.as_deref().unwrap_or_default().len()
    );

    let mut expressions = Recorder::default();
    let call = Expr::Call {
        function: Box::new(Expr::Ident(0)),
        arguments: vec![Expr::Ident(1)],
    };
    walk_expr(&mut expressions, &call);
    assert_eq!(expressions.expressions, 1);
}
