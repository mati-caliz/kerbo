use super::{
    Align, Doc, GroupOptions, PrintOptions, align, can_break, concat, conditional_group, dedent,
    dedent_to_root, fill, group, group_with, hardline, if_break, indent, indent_if_break, join, label, line,
    line_suffix, literalline, mark_as_root, print_doc_to_string, softline, text, will_break,
};

const FIRST_GROUP: usize = 1;

fn texts(words: &[&str]) -> Vec<Doc> {
    words.iter().map(|word| text(word)).collect()
}

fn print(doc: &Doc, print_width: usize) -> String {
    print_doc_to_string(
        doc,
        PrintOptions {
            print_width,
            tab_width: 2,
            use_tabs: false,
        },
    )
}

// Las salidas esperadas son las de `doc.printer.printDocToString` de Prettier 3.10.2 con los mismos
// documentos (`.parity/prettier-node/docs.mjs`).
#[test]
fn groups_stay_flat_when_they_fit_and_break_when_they_do_not() {
    let pair = |first: &str, second: &str| group(concat(vec![text(first), line(), text(second)]));
    assert_eq!(print(&pair("a", "b"), 80), "a b");
    assert_eq!(print(&pair("aaaa", "bbbb"), 5), "aaaa\nbbbb");
    let arguments = join(
        &concat(vec![text(","), line()]),
        texts(&["argumento1", "argumento2", "argumento3"]),
    );
    let call = group(concat(vec![
        text("f("),
        indent(concat(vec![softline(), arguments])),
        softline(),
        text(")"),
    ]));
    assert_eq!(
        print(&call, 20),
        "f(\n  argumento1,\n  argumento2,\n  argumento3\n)"
    );
}

#[test]
fn fill_puts_as_many_words_as_fit_on_each_line() {
    let words = "uno dos tres cuatro cinco seis siete ocho nueve diez";
    let mut parts = Vec::new();
    for (position, word) in words.split(' ').enumerate() {
        if position > 0 {
            parts.push(line());
        }
        parts.push(text(word));
    }
    assert_eq!(
        print(&fill(parts), 15),
        "uno dos tres\ncuatro cinco\nseis siete ocho\nnueve diez"
    );
}

#[test]
fn if_break_and_indent_if_break_follow_the_group_they_name() {
    let list = group_with(
        concat(vec![
            text("["),
            indent(concat(vec![
                softline(),
                text("elemento1,"),
                line(),
                text("elemento2"),
            ])),
            softline(),
            text("]"),
        ]),
        GroupOptions {
            id: Some(FIRST_GROUP),
            ..GroupOptions::default()
        },
    );
    let doc = concat(vec![
        list,
        if_break(text(" partido"), text(" plano"), Some(FIRST_GROUP)),
    ]);
    assert_eq!(print(&doc, 15), "[\n  elemento1,\n  elemento2\n] partido");
    let assignment = group_with(
        concat(vec![text("x ="), line()]),
        GroupOptions {
            id: Some(FIRST_GROUP),
            ..GroupOptions::default()
        },
    );
    let value = group(concat(vec![text("valor"), line(), text("largo")]));
    let assigned = concat(vec![assignment, indent_if_break(value, Some(FIRST_GROUP), false)]);
    assert_eq!(print(&assigned, 8), "x =\nvalor\n  largo");
}

#[test]
fn line_suffixes_wait_for_the_end_of_the_line() {
    let before_line = concat(vec![
        text("a"),
        line_suffix(text(" // comentario")),
        text(";"),
        hardline(),
        text("b"),
    ]);
    assert_eq!(print(&before_line, 80), "a; // comentario\nb");
    let before_boundary = concat(vec![
        text("a"),
        line_suffix(text(" // c")),
        Doc::LineSuffixBoundary,
        text("b"),
    ]);
    assert_eq!(print(&before_boundary, 80), "a // c\nb");
}

#[test]
fn hard_lines_break_every_enclosing_group() {
    let hard = group(concat(vec![text("a"), line(), text("b"), hardline(), text("c")]));
    assert!(will_break(&hard));
    assert_eq!(print(&hard, 80), "a\nb\nc");
    let labeled = label("etiqueta", text("a"));
    assert_eq!(labeled.label_name(), Some("etiqueta"));
    let parent = group(concat(vec![labeled, line(), text("b"), Doc::BreakParent]));
    assert_eq!(print(&parent, 80), "a\nb");
}

#[test]
fn alignments_and_literal_lines_follow_the_indentation_rules() {
    let literal = indent(concat(vec![
        text("a"),
        hardline(),
        text("b"),
        literalline(),
        text("c"),
    ]));
    assert_eq!(print(&literal, 80), "a\n  b\nc");
    let quoted = align(
        Align::Text("> ".into()),
        concat(vec![text("a"), hardline(), text("b")]),
    );
    assert_eq!(print(&quoted, 80), "a\n> b");
    let dedented = indent(align(
        Align::Spaces(3),
        concat(vec![
            text("a"),
            hardline(),
            dedent(concat(vec![text("b"), hardline(), text("c")])),
        ]),
    ));
    assert_eq!(print(&dedented, 80), "a\n     b\n  c");
    let rooted = indent(mark_as_root(indent(concat(vec![
        text("a"),
        hardline(),
        dedent_to_root(concat(vec![text("b"), hardline(), text("c")])),
    ]))));
    assert_eq!(print(&rooted, 80), "a\n    b\n  c");
    let trimmed = indent(concat(vec![text("a"), hardline(), Doc::Trim, text("b")]));
    assert_eq!(print(&trimmed, 80), "a\nb");
    let tabs = print_doc_to_string(
        &indent(concat(vec![text("a"), hardline(), text("b")])),
        PrintOptions {
            print_width: 80,
            tab_width: 2,
            use_tabs: true,
        },
    );
    assert_eq!(tabs, "a\n\tb");
}

#[test]
fn conditional_groups_take_the_first_state_that_fits() {
    let short = conditional_group(vec![
        text("corto"),
        concat(vec![text("muy"), hardline(), text("largo")]),
    ]);
    assert_eq!(print(&short, 3), "muy\nlargo");
    let middle = conditional_group(vec![
        concat(vec![text("aaaa"), line(), text("bbbb")]),
        group(concat(vec![text("aaaa"), softline(), text("bb")])),
        concat(vec![text("fin"), hardline(), text("x")]),
    ]);
    assert_eq!(print(&middle, 7), "aaaabb");
}

#[test]
fn can_break_finds_any_line() {
    assert!(can_break(&group(concat(vec![text("a"), softline()]))));
    assert!(!can_break(&text("a")));
    assert!(!will_break(&group(concat(vec![text("a"), line()]))));
}

#[test]
fn measures_text_like_prettier_get_string_width() {
    use super::width::string_width;
    assert_eq!(string_width("abc"), 3);
    assert_eq!(string_width("año"), 3);
    assert_eq!(string_width("日本"), 4);
    assert_eq!(string_width("e\u{301}"), 1);
    assert_eq!(string_width("\u{7}a"), 1);
}
