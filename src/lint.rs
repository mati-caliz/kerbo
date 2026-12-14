pub mod ecmascript;
mod final_class;
mod final_parameters;
pub mod go;
mod imports;
pub mod java;
mod java_already_assigned;
mod java_branch_facts;
pub mod java_call_roots;
pub mod java_called_receivers;
pub mod java_calls;
mod java_chain_uses;
pub mod java_chains;
mod java_collection_builders;
mod java_collection_factory;
pub mod java_constants;
mod java_constructor_throws;
pub mod java_contract_calls;
mod java_contract_interpreter;
pub mod java_contracts;
mod java_curly;
mod java_deserialization;
mod java_design;
mod java_enhanced_switch;
pub mod java_exact_roots;
mod java_fall_through;
pub mod java_field_initializers;
pub mod java_fields;
mod java_final_fields;
mod java_flow;
mod java_functional_arguments;
pub mod java_generics;
mod java_hidden;
mod java_hidden_classes;
mod java_implicit_constructor;
pub mod java_import_shadows;
pub mod java_inference;
mod java_inferred_roots;
mod java_inherited_parameters;
mod java_javadoc;
mod java_javadoc_checks;
mod java_javadoc_lexer;
mod java_javadoc_parse;
mod java_javadoc_scope;
mod java_javadoc_tags;
mod java_lambda_flows;
pub mod java_lambda_returns;
pub mod java_lambda_targets;
mod java_list_sort;
mod java_map_api;
mod java_math_api;
mod java_min_max;
pub mod java_nested_arguments;
mod java_null_checks;
mod java_null_conditions;
mod java_null_correlations;
mod java_null_facts;
pub mod java_null_flow;
mod java_null_forwarding;
mod java_null_getters;
pub mod java_null_inference;
mod java_null_keys;
mod java_null_literals;
mod java_null_loops;
mod java_null_origin;
mod java_null_returns;
mod java_null_uses;
pub mod java_nullable_fields;
pub mod java_nullness_annotations;
mod java_numeric_types;
mod java_optional;
mod java_order;
pub mod java_owner;
mod java_padding;
mod java_paren_pad;
mod java_pattern_casts;
mod java_pattern_variable;
pub mod java_pmd_suppressions;
mod java_read_write_string;
pub mod java_receiver_arguments;
pub mod java_receivers;
mod java_redundant_nullable;
mod java_repeat_loop;
mod java_resource_escapes;
pub mod java_resources;
mod java_results;
mod java_returned_operands;
pub mod java_returns;
pub mod java_same_value;
pub mod java_sequenced_collection;
mod java_sequenced_receivers;
mod java_shapes;
pub mod java_size_is_empty;
mod java_spacing;
pub mod java_static_imports;
mod java_static_modifiers;
mod java_style;
mod java_switch;
mod java_switch_assignment;
pub mod java_taint;
mod java_text;
mod java_text_block;
pub mod java_throws;
mod java_tokens;
pub mod java_type_arguments;
pub mod java_type_bounds;
pub mod java_type_variables;
mod java_unannotated_parameters;
mod java_unboxing;
mod java_unicode_escapes;
mod java_wrap;
mod modifiers;
pub mod python;
mod recovered;
mod references;
pub mod taint;

use std::path::Path;

use tree_sitter::{Node, Point};

use crate::analysis::SourceUnit;
use crate::fix::Fix;
use crate::language::Language;
use crate::limits::{JavaReference, Limits, Preset};
use crate::profile::LintStyle;
use crate::rules::{EslintRule, GoRule, JavaRule, PythonRule, RuleId, TaintRule};
use crate::syntax::one_based;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportRedundancy {
    JavaLang,
    SamePackage,
    Duplicate { first_line: usize },
}

// Lo que JavadocMethod y JavadocType de Checkstyle encuentran en las etiquetas de un Javadoc que sí
// existe: el sujeto es la etiqueta (`@param x`, `@return`, `{@inheritDoc}`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JavadocTagProblem {
    Missing,
    Unused,
    Duplicate,
    Unknown,
    InvalidInheritDoc,
    ParseError,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LintKind {
    UnusedImport,
    RedundantImport(ImportRedundancy),
    StarImport,
    RedundantModifier,
    FinalParameter,
    FinalClass,
    Python(PythonRule),
    Eslint(EslintRule),
    Go(GoRule),
    Java(JavaRule),
    Taint(TaintRule),
    Javadoc(JavaRule, JavadocTagProblem),
}

impl LintKind {
    pub const fn rule(self) -> RuleId {
        match self {
            Self::Eslint(rule) => RuleId::Eslint(rule),
            Self::UnusedImport => RuleId::UnusedImport,
            Self::RedundantImport(_) => RuleId::RedundantImport,
            Self::StarImport => RuleId::StarImport,
            Self::RedundantModifier => RuleId::RedundantModifier,
            Self::FinalParameter => RuleId::FinalParameter,
            Self::FinalClass => RuleId::FinalClass,
            Self::Python(rule) => RuleId::Python(rule),
            Self::Go(rule) => RuleId::Go(rule),
            Self::Java(rule) | Self::Javadoc(rule, _) => RuleId::Java(rule),
            Self::Taint(rule) => RuleId::Taint(rule),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintFinding {
    pub kind: LintKind,
    pub line: usize,
    pub column: usize,
    pub subject: String,
    pub fix: Option<Fix>,
}

const DECLARATION_SUFFIXES: [&str; 3] = [".d.ts", ".d.cts", ".d.mts"];
const DECLARATION_MARK: &str = ".d.";
const TYPESCRIPT_SUFFIX: &str = ".ts";

pub const LINT_RULES: [RuleId; 6] = [
    RuleId::UnusedImport,
    RuleId::RedundantImport,
    RuleId::StarImport,
    RuleId::RedundantModifier,
    RuleId::FinalParameter,
    RuleId::FinalClass,
];

pub use ecmascript::{DisabledRange, disabled_ranges as eslint_disabled_ranges};
pub use go::analysis_context as go_analysis_context;
pub use go::nolint_ranges as go_nolint_ranges;
pub use java_style::relaxed_by as java_relaxed_by;
pub use python::analysis_context as python_analysis_context;
pub use python::relaxed_by as python_relaxed_by;

pub fn find_lints(
    root: Node<'_>,
    unit: SourceUnit<'_>,
    style: LintStyle,
    limits: &Limits,
) -> Vec<LintFinding> {
    match style {
        LintStyle::Unmeasured => Vec::new(),
        LintStyle::Checkstyle => java_lints(root, unit.source, limits),
        LintStyle::Ruff => python::findings(root, unit.source, limits, unit.path),
        LintStyle::GolangciLint => go::findings(root, unit, limits),
        LintStyle::Eslint => {
            let file = ecmascript::SourceFile {
                source: unit.source,
                declaration_file: unit.path.is_some_and(is_declaration_file),
            };
            ecmascript::reported(root, file, limits)
        }
    }
}

pub fn eslint_relaxed_by(preset: Preset, language: Language) -> Vec<RuleId> {
    ecmascript::relaxed_by(preset, language)
}

fn is_declaration_file(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    DECLARATION_SUFFIXES.iter().any(|suffix| name.ends_with(suffix))
        || name.find(DECLARATION_MARK).is_some_and(|start| {
            name.get(start..)
                .is_some_and(|rest| rest.len() > DECLARATION_MARK.len() && rest.ends_with(TYPESCRIPT_SUFFIX))
        })
}

fn java_lints(root: Node<'_>, source: &[u8], limits: &Limits) -> Vec<LintFinding> {
    let family_off = JavaRule::ALL
        .into_iter()
        .all(|rule| limits.get(RuleId::Java(rule)).is_none());
    if family_off && LINT_RULES.iter().all(|&rule| limits.get(rule).is_none()) {
        return Vec::new();
    }
    let mut findings = imports::reported(root, source, limits.java_reference());
    findings.extend(modifiers::reported(root, source, limits.java_reference()));
    findings.extend(final_parameters::reported(root, source));
    findings.extend(final_class::reported(root, source, limits.java_reference()));
    let nodes = crate::syntax::descendants(root);
    findings.extend(java_style::reported(&nodes, source));
    findings.extend(java_shapes::reported(&nodes, source));
    findings.extend(java_flow::reported(&nodes, source));
    findings.extend(java_fall_through::reported(&nodes, source));
    findings.extend(java_enhanced_switch::reported(
        &nodes,
        source,
        limits.java_release(),
    ));
    findings.extend(java_text::reported(&nodes, source));
    findings.extend(java_javadoc::reported(&nodes, source));
    findings.extend(java_design::reported(&nodes, source));
    findings.extend(java_order::reported(&nodes, source));
    findings.extend(java_hidden::reported(root, source));
    let tokens = java_tokens::tokens(root);
    let lines = java_tokens::Lines::new(source);
    findings.extend(java_spacing::reported(&nodes, &tokens, &lines, source));
    findings.extend(java_padding::reported(&nodes, &tokens, &lines, source));
    findings.extend(java_curly::reported(&nodes, &lines));
    findings.extend(java_wrap::reported(&tokens));
    findings.extend(java_paren_pad::reported(&tokens, &lines));
    findings.extend(java_same_value::reported(root, source));
    findings.extend(java_optional::reported(&nodes, source));
    findings.extend(java_already_assigned::reported(&nodes, source));
    findings.extend(java_returned_operands::reported(&nodes, source));
    findings.extend(java_redundant_nullable::reported(&nodes, source));
    findings.extend(java_final_fields::reported(root, source));
    findings.extend(java_unicode_escapes::reported(
        root,
        source,
        limits.java_encoding(),
    ));
    findings.extend(java_list_sort::reported(root, source, limits.java_release()));
    findings.extend(java_map_api::reported(root, source, limits.java_release()));
    findings.extend(java_min_max::reported(root, source));
    findings.extend(java_math_api::reported(root, source, limits.java_release()));
    findings.extend(java_size_is_empty::reported(root, source, limits.java_release()));
    findings.extend(java_sequenced_collection::reported(
        root,
        source,
        limits.java_release(),
    ));
    findings.extend(java_text_block::reported(root, source, limits.java_release()));
    findings.extend(java_pattern_variable::reported(
        root,
        source,
        limits.java_release(),
    ));
    findings.extend(java_pattern_casts::reported(root, source, limits.java_release()));
    findings.extend(java_repeat_loop::reported(root, source, limits.java_release()));
    findings.extend(java_read_write_string::reported(
        root,
        source,
        limits.java_release(),
    ));
    findings.extend(java_collection_factory::reported(
        root,
        source,
        limits.java_release(),
    ));
    findings.extend(java_static_modifiers::reported(root, source));
    findings.retain(|finding| limits.get(finding.kind.rule()).is_some());
    if limits.java_reference() == JavaReference::Pmd {
        java_pmd_suppressions::drop_suppressed(&mut findings, root, source);
    }
    findings.sort_by_key(|finding| (finding.line, finding.column));
    findings
}

fn finding(kind: LintKind, position: Node<'_>, subject: &str, fix: Option<Fix>) -> LintFinding {
    finding_at(kind, position.start_position(), subject, fix)
}

pub fn finding_at(kind: LintKind, start: Point, subject: &str, fix: Option<Fix>) -> LintFinding {
    LintFinding {
        kind,
        line: one_based(start.row),
        column: one_based(start.column),
        subject: subject.to_owned(),
        fix,
    }
}

#[cfg(test)]
mod java_api_fixture_tests;
#[cfg(test)]
mod java_collection_factory_tests;
#[cfg(test)]
mod java_curly_tests;
#[cfg(test)]
mod java_empty_statement_tests;
#[cfg(test)]
mod java_enhanced_switch_tests;
#[cfg(test)]
mod java_fall_through_tests;
#[cfg(test)]
mod java_hidden_tests;
#[cfg(test)]
mod java_inspection_tests;
#[cfg(test)]
mod java_javadoc_parse_tests;
#[cfg(test)]
mod java_javadoc_tests;
#[cfg(test)]
mod java_list_sort_tests;
#[cfg(test)]
mod java_map_api_tests;
#[cfg(test)]
mod java_math_api_tests;
#[cfg(test)]
mod java_min_max_tests;
#[cfg(test)]
mod java_pattern_variable_tests;
#[cfg(test)]
mod java_pmd_tests;
#[cfg(test)]
mod java_read_write_string_tests;
#[cfg(test)]
mod java_redundant_nullable_tests;
#[cfg(test)]
mod java_sequenced_collection_tests;
#[cfg(test)]
mod java_size_is_empty_tests;
#[cfg(test)]
mod java_static_modifiers_tests;
#[cfg(test)]
mod java_text_block_tests;
#[cfg(test)]
mod java_unicode_escape_tests;
#[cfg(test)]
mod tests;
