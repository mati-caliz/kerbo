use super::parse_program;

fn describe(source: &str) -> String {
    let (ast, root) = parse_program(source).expect("el conversor conoce toda la sintaxis");
    ast.describe(root)
}

#[test]
fn converts_statements_and_expressions_to_estree() {
    assert_eq!(
        describe("\"use strict\";\nconst a = 1, b;\n"),
        "(Program directives=[(Directive value=(DirectiveLiteral raw=\"\"use strict\"\"))] \
         body=[(VariableDeclaration kind=\"const\" declarations=[(VariableDeclarator id=(Identifier name=\"a\") \
         init=(NumericLiteral raw=\"1\")) (VariableDeclarator id=(Identifier name=\"b\"))])])"
    );
    assert_eq!(
        describe("f(x)(\"y\").z[0] = a && b + c;"),
        "(Program directives=[] body=[(ExpressionStatement expression=(AssignmentExpression \
         left=(MemberExpression object=(MemberExpression object=(CallExpression callee=(CallExpression \
         callee=(Identifier name=\"f\") arguments=[(Identifier name=\"x\")] optional=false) \
         arguments=[(StringLiteral raw=\"\"y\"\")] optional=false) property=(Identifier name=\"z\") \
         computed=false optional=false) property=(NumericLiteral raw=\"0\") computed=true optional=false) \
         operator=\"=\" right=(LogicalExpression left=(Identifier name=\"a\") operator=\"&&\" \
         right=(BinaryExpression left=(Identifier name=\"b\") operator=\"+\" right=(Identifier name=\"c\")))))])"
    );
}

#[test]
fn marks_parenthesized_expressions_like_babel() {
    assert_eq!(
        describe("(p);"),
        "(Program directives=[] body=[(ExpressionStatement expression=(Identifier name=\"p\" parenthesized=true))])"
    );
}

#[test]
fn reports_syntax_the_converter_does_not_know_yet() {
    let failure = parse_program("class A {}").err();
    assert_eq!(
        failure.map(|failure| failure.kind),
        Some("class_declaration".to_owned())
    );
}

#[test]
fn reads_fields_by_name_like_the_prettier_printer() {
    let (ast, root) = parse_program("a.b(c);").expect("el conversor conoce toda la sintaxis");
    let statement = ast
        .list(root, "body")
        .first()
        .copied()
        .flatten()
        .expect("una sentencia");
    let call = ast.child(statement, "expression").expect("una expresión");
    assert_eq!(ast.kind(call), "CallExpression");
    assert_eq!(ast.range(call), 0..6);
    assert!(!ast.flag(call, "optional"));
    let callee = ast.child(call, "callee").expect("lo que se llama");
    let property = ast.child(callee, "property").expect("la propiedad");
    assert_eq!(ast.text(property, "name"), Some("b"));
    assert_eq!(ast.list(call, "arguments").len(), 1);
    assert_eq!(ast.text(call, "callee"), None);
    assert!(ast.child(call, "arguments").is_none());
}
