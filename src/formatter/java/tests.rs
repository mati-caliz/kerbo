use super::{format, format_core};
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
    let actual = format_core(source).expect("el formateador conoce toda la sintaxis del fixture");
    assert!(actual == expected, "{}", first_difference(&actual, expected));
    assert_eq!(
        format_core(expected).as_deref(),
        Ok(expected),
        "formatear dos veces cambia"
    );
}

// Contra gjf sin `--skip-*`, como lo usa cualquiera.
fn assert_fully_formats_like_gjf(source: &str, expected: &str) {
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
    assert_eq!(format_core(&source), Ok(expected));
}

#[test]
fn reports_the_line_of_a_syntax_error() {
    let failure = format_core("class A {\n  void f() {\n    int = ;\n  }\n}\n");
    assert!(
        matches!(failure, Err(Unparsable::SyntaxError { line: 3 })),
        "{failure:?}"
    );
}

#[test]
fn reports_syntax_that_is_not_ported_yet() {
    let failure = format_core("package p;\n\nvoid main() {}\n");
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

const MODIFIERS_SOURCE: &str = include_str!("fixtures/modifiers.java");
const MODIFIERS_EXPECTED: &str = include_str!("fixtures/modifiers.gjf");

#[test]
fn reorders_modifiers_like_gjf() {
    assert_fully_formats_like_gjf(MODIFIERS_SOURCE, MODIFIERS_EXPECTED);
}

const IMPORTS_SOURCE: &str = include_str!("fixtures/imports.java");
const IMPORTS_EXPECTED: &str = include_str!("fixtures/imports.gjf");

#[test]
fn removes_unused_imports_and_sorts_them_like_gjf() {
    assert_fully_formats_like_gjf(IMPORTS_SOURCE, IMPORTS_EXPECTED);
}

#[test]
fn leaves_imports_separated_by_a_block_comment_as_they_are() {
    let failure = format("import a.B;\n/* x */\nimport a.C;\n\nclass D { B b; C c; }\n");
    assert_eq!(failure, Err(Unparsable::SeparatedImports { line: 3 }));
}

#[test]
fn finds_javadoc_references_split_across_lines() {
    let mut names = std::collections::HashSet::new();
    super::javadoc_references::javadoc_references(
        "/**\n * Usa {@link\n * Hashtable} y {@code {@link Code}}.\n * @see java.util.List#of(Map.Entry, int[])\n */",
        &mut names,
    );
    let mut found: Vec<&str> = names.iter().map(String::as_str).collect();
    found.sort_unstable();
    assert_eq!(found, ["Hashtable", "Map", "java"]);
}

const JAVADOC_SOURCE: &str = include_str!("fixtures/javadoc.java");
const JAVADOC_EXPECTED: &str = include_str!("fixtures/javadoc.gjf");

#[test]
fn formats_javadoc_like_gjf() {
    assert_fully_formats_like_gjf(JAVADOC_SOURCE, JAVADOC_EXPECTED);
}

const STRINGS_SOURCE: &str = include_str!("fixtures/strings.java");
const STRINGS_EXPECTED: &str = include_str!("fixtures/strings.gjf");

#[test]
fn wraps_long_strings_and_reindents_text_blocks_like_gjf() {
    assert_fully_formats_like_gjf(STRINGS_SOURCE, STRINGS_EXPECTED);
}

const MARKDOWN_JAVADOC_SOURCE: &str = include_str!("fixtures/markdown_javadoc.java");
const MARKDOWN_JAVADOC_EXPECTED: &str = include_str!("fixtures/markdown_javadoc.gjf");

#[test]
fn formats_plain_markdown_javadoc_like_gjf() {
    assert_fully_formats_like_gjf(MARKDOWN_JAVADOC_SOURCE, MARKDOWN_JAVADOC_EXPECTED);
}
