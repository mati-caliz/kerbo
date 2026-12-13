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
    let failure = format("package p;\n\nvoid main() {}\n");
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

const TYPES_SOURCE: &str = include_str!("fixtures/types.java");
const TYPES_EXPECTED: &str = include_str!("fixtures/types.gjf");

#[test]
fn formats_annotated_types_patterns_and_union_catches_like_gjf() {
    assert_formats_like_gjf(TYPES_SOURCE, TYPES_EXPECTED);
}

const DECLARATIONS_SOURCE: &str = include_str!("fixtures/declarations.java");
const DECLARATIONS_EXPECTED: &str = include_str!("fixtures/declarations.gjf");

#[test]
fn formats_enums_records_and_annotation_types_like_gjf() {
    assert_formats_like_gjf(DECLARATIONS_SOURCE, DECLARATIONS_EXPECTED);
}

const SWITCHES_SOURCE: &str = include_str!("fixtures/switches.java");
const SWITCHES_EXPECTED: &str = include_str!("fixtures/switches.gjf");

#[test]
fn formats_switch_statements_and_expressions_like_gjf() {
    assert_formats_like_gjf(SWITCHES_SOURCE, SWITCHES_EXPECTED);
}

const TEXT_BLOCKS_SOURCE: &str = include_str!("fixtures/text_blocks.java");
const TEXT_BLOCKS_EXPECTED: &str = include_str!("fixtures/text_blocks.gjf");

#[test]
fn formats_text_blocks_like_gjf() {
    assert_formats_like_gjf(TEXT_BLOCKS_SOURCE, TEXT_BLOCKS_EXPECTED);
}

const MODULE_SOURCE: &str = include_str!("fixtures/module.java");
const MODULE_EXPECTED: &str = include_str!("fixtures/module.gjf");

#[test]
fn formats_module_declarations_like_gjf() {
    assert_formats_like_gjf(MODULE_SOURCE, MODULE_EXPECTED);
}

const MARKDOWN_SOURCE: &str = include_str!("fixtures/markdown.java");
const MARKDOWN_EXPECTED: &str = include_str!("fixtures/markdown.gjf");

#[test]
fn keeps_markdown_javadoc_comments_like_gjf() {
    assert_formats_like_gjf(MARKDOWN_SOURCE, MARKDOWN_EXPECTED);
}
