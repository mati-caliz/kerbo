use super::format;
use crate::formatter::Unparsable;

const SKELETON_SOURCE: &str = include_str!("fixtures/skeleton.java");
const SKELETON_EXPECTED: &str = include_str!("fixtures/skeleton.gjf");

fn first_difference(actual: &str, expected: &str) -> String {
    let mismatch = actual
        .lines()
        .zip(expected.lines())
        .enumerate()
        .find(|(_, (actual_line, expected_line))| actual_line != expected_line);
    match mismatch {
        Some((index, (actual_line, expected_line))) => format!(
            "línea {}:\n  kerbo: {actual_line}\n  gjf:   {expected_line}",
            index.saturating_add(1)
        ),
        None => format!(
            "kerbo escribió {} líneas y gjf {}",
            actual.lines().count(),
            expected.lines().count()
        ),
    }
}

fn assert_formats_like_gjf(source: &str, expected: &str) {
    let actual = format(source).expect("el formateador conoce toda la sintaxis del fixture");
    assert!(actual == expected, "{}", first_difference(&actual, expected));
    assert_eq!(
        format(expected).as_deref(),
        Ok(expected),
        "formatear dos veces cambia"
    );
}

#[test]
fn formats_packages_imports_and_class_skeletons_like_gjf() {
    assert_formats_like_gjf(SKELETON_SOURCE, SKELETON_EXPECTED);
}

const MEMBERS_SOURCE: &str = include_str!("fixtures/members.java");
const MEMBERS_EXPECTED: &str = include_str!("fixtures/members.gjf");

#[test]
fn formats_members_statements_and_expressions_like_gjf() {
    assert_formats_like_gjf(MEMBERS_SOURCE, MEMBERS_EXPECTED);
}

const ANNOTATIONS_SOURCE: &str = include_str!("fixtures/annotations.java");
const ANNOTATIONS_EXPECTED: &str = include_str!("fixtures/annotations.gjf");

#[test]
fn formats_array_values_of_annotations_like_gjf() {
    assert_formats_like_gjf(ANNOTATIONS_SOURCE, ANNOTATIONS_EXPECTED);
}

const CALLS_SOURCE: &str = include_str!("fixtures/calls.java");
const CALLS_EXPECTED: &str = include_str!("fixtures/calls.gjf");

#[test]
fn formats_calls_comments_and_try_statements_like_gjf() {
    assert_formats_like_gjf(CALLS_SOURCE, CALLS_EXPECTED);
}

#[test]
fn keeps_the_line_separator_of_the_source() {
    let source = SKELETON_SOURCE.replace('\n', "\r\n");
    let expected = SKELETON_EXPECTED.replace('\n', "\r\n");
    assert_eq!(format(&source), Ok(expected));
}

#[test]
fn reports_the_line_of_a_syntax_error() {
    let failure = format("class A {\n  void f() {\n    int = ;\n  }\n}\n");
    assert!(
        matches!(failure, Err(Unparsable::SyntaxError { line: 3 })),
        "{failure:?}"
    );
}

#[test]
fn reports_syntax_that_is_not_ported_yet() {
    let failure = format("package p;\n\n@interface Marker {}\n");
    assert!(
        matches!(failure, Err(Unparsable::UnsupportedSyntax { line: 3, .. })),
        "{failure:?}"
    );
}

const TABLES_SOURCE: &str = include_str!("fixtures/tables.java");
const TABLES_EXPECTED: &str = include_str!("fixtures/tables.gjf");

#[test]
fn formats_arguments_written_as_tables_like_gjf() {
    assert_formats_like_gjf(TABLES_SOURCE, TABLES_EXPECTED);
}
