use super::{angle_arguments_length, fragment_length};
use crate::macro_rules::definition::FragmentKind;
use crate::macro_rules::tests::trees;

fn assert_lengths(kind: FragmentKind, cases: &[(&str, Option<usize>)]) {
    for (text, expected) in cases {
        assert_eq!(
            fragment_length(kind, &trees(text)),
            *expected,
            "{kind:?} en `{text}`"
        );
    }
}

#[test]
fn nothing_matches_an_empty_input() {
    assert_eq!(fragment_length(FragmentKind::Tt, &[]), None);
    assert_lengths(FragmentKind::Tt, &[("(a b) c", Some(1))]);
}

#[test]
fn single_token_fragments() {
    assert_lengths(FragmentKind::Ident, &[("x y", Some(1)), ("_", None), ("1", None)]);
    assert_lengths(FragmentKind::Lifetime, &[("'a x", Some(1)), ("a", None)]);
    assert_lengths(
        FragmentKind::Literal,
        &[
            ("-1 x", Some(2)),
            ("true", Some(1)),
            ("\"text\"", Some(1)),
            ("x", None),
            ("- x", None),
        ],
    );
    assert_lengths(FragmentKind::Block, &[("{ x } y", Some(1)), ("(x)", None)]);
}

#[test]
fn visibility_takes_the_restriction_only_when_it_is_one() {
    assert_lengths(
        FragmentKind::Vis,
        &[
            ("pub(crate) fn", Some(2)),
            ("pub(in a::b) x", Some(2)),
            ("pub(super) x", Some(2)),
            ("pub (A, B)", Some(1)),
            ("pub fn", Some(1)),
            ("fn", Some(0)),
        ],
    );
}

#[test]
fn meta_is_a_path_with_its_arguments_or_its_value() {
    assert_lengths(
        FragmentKind::Meta,
        &[
            ("derive(Debug) x", Some(2)),
            ("doc = \"x\" y", Some(4)),
            ("a::b c", Some(3)),
            ("::a", Some(2)),
            ("= x", None),
        ],
    );
}

#[test]
fn statements_are_lets_items_or_expressions() {
    assert_lengths(
        FragmentKind::Stmt,
        &[
            ("let x = 1 + 2; y", Some(6)),
            ("let x; y", Some(2)),
            ("let x", Some(2)),
            ("let Some(x) = y else { return } z", Some(7)),
            ("let x = y else z", Some(4)),
            ("fn f() {} x", Some(4)),
            ("const { 1 } + 2", Some(4)),
            ("x + 1; y", Some(3)),
        ],
    );
}

#[test]
fn patterns_stop_at_arms_separators_and_guards() {
    assert_lengths(
        FragmentKind::Pat,
        &[
            ("Some(x) | None => y", Some(4)),
            ("x if y", Some(1)),
            ("x in y", Some(1)),
            ("=> x", None),
        ],
    );
    assert_lengths(
        FragmentKind::PatParam,
        &[("Some(x) | None", Some(2)), ("x = 1", Some(1))],
    );
}

#[test]
fn types_balance_their_angle_brackets() {
    assert_lengths(
        FragmentKind::Ty,
        &[
            ("Vec<Vec<u8>> = x", Some(6)),
            ("&'a str, x", Some(3)),
            ("A > b", Some(1)),
            ("[u8; 4] x", Some(2)),
            ("fn() {}", Some(2)),
            ("Box<dyn Fn() -> u8> where", Some(8)),
            ("u8 as u16", Some(1)),
            ("as x", None),
            ("{ x }", None),
            ("1", None),
            ("> x", None),
        ],
    );
    assert_lengths(FragmentKind::Path, &[("a::b::<C>; x", Some(7))]);
}

#[test]
fn items_end_at_their_body_or_their_semicolon() {
    assert_lengths(
        FragmentKind::Item,
        &[
            ("#[inline] pub fn f() {} x", Some(7)),
            ("#[a] #[b] struct S; x", Some(7)),
            ("use a::b; x", Some(5)),
            ("const X: u8 = 1; y", Some(7)),
            ("const fn f() {} y", Some(5)),
            ("struct S", Some(2)),
            ("pub", None),
            ("#[a]", None),
        ],
    );
}

#[test]
fn angle_arguments_end_at_the_matching_close() {
    assert_eq!(angle_arguments_length(&trees("<A, B<C>> rest")), 7);
    assert_eq!(angle_arguments_length(&trees("<A = B> rest")), 5);
    assert_eq!(angle_arguments_length(&trees("<A, B")), 4);
}
