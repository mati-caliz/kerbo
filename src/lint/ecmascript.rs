mod accessors;
mod arrays;
mod assignments;
mod blocks;
mod casts;
mod comments;
mod comparisons;
mod constant_binary;
mod constant_condition;
mod constants;
mod core_recommended;
mod disable_directives;
pub use disable_directives::{DisabledRange, disabled_ranges};
mod combining_marks;
mod duplicates;
mod errors;
mod escapes;
mod expressions;
mod fallthrough;
mod finally;
mod for_direction;
mod irregular_whitespace;
mod members;
mod misleading_classes;
mod modules;
mod multiline;
mod no_var;
mod nodes;
mod numbers;
mod optional_chains;
mod paths;
mod prefer_const;
mod presets;
mod private_members;
mod redeclare;
mod regex_class_sequences;
mod regex_code_units;
mod regex_rules;
mod regex_syntax;
mod regexes;
mod repair;
mod restricted;
mod scope;
mod self_assign;
mod spread;
mod statements;
mod strings;
mod super_calls;
pub mod taint;
mod token_index;
mod tokens;
mod triple_slash;
mod typescript;
mod typescript_recommended;
mod undefined_names;
mod unreachable;
mod unused;
mod useless_assignment;
mod wrappers;

use std::cell::OnceCell;

use tree_sitter::Node;

use self::paths::Flow;
use self::scope::ScopeTree;
use super::{LintFinding, LintKind, finding};
use crate::fix::Fix;
use crate::limits::Limits;
use crate::rules::{EslintRule, RuleId};
use crate::syntax::descendants;

pub use presets::relaxed_by;

type Check = fn(&Context<'_, '_>) -> Vec<LintFinding>;

const CHECKS: &[(EslintRule, Check)] = &[
    (EslintRule::NoDebugger, statements::debugger),
    (EslintRule::NoEmpty, statements::empty_blocks),
    (EslintRule::NoCaseDeclarations, statements::case_declarations),
    (EslintRule::NoCondAssign, statements::conditional_assignments),
    (EslintRule::NoPrototypeBuiltins, statements::prototype_builtins),
    (EslintRule::NoExplicitAny, typescript::explicit_any),
    (EslintRule::NoNonNullAssertion, typescript::non_null_assertions),
    (EslintRule::NoThisAlias, typescript::this_aliases),
    (EslintRule::NoEmptyObjectType, typescript::empty_object_types),
    (EslintRule::BanTsComment, comments::ts_comments),
    (EslintRule::NoDuplicateCase, duplicates::duplicate_cases),
    (EslintRule::NoDupeElseIf, duplicates::duplicate_else_ifs),
    (EslintRule::NoDupeKeys, duplicates::duplicate_keys),
    (EslintRule::NoUnusedVars, unused::unused_variables),
    (EslintRule::PreferConst, prefer_const::prefer_const),
    (EslintRule::NoVar, no_var::var_declarations),
    (EslintRule::NoRequireImports, modules::require_imports),
    (EslintRule::PreferRestParams, modules::rest_parameters),
    (EslintRule::NoUnusedExpressions, expressions::unused_expressions),
    (EslintRule::NoUselessEscape, escapes::useless_escapes),
    (EslintRule::NoRedeclare, redeclare::redeclarations),
    (EslintRule::NoFuncAssign, redeclare::function_assignments),
    (EslintRule::NoWrapperObjectTypes, wrappers::wrapper_object_types),
    (EslintRule::NoUnsafeFunctionType, wrappers::unsafe_function_types),
    (
        EslintRule::TripleSlashReference,
        triple_slash::triple_slash_references,
    ),
    (EslintRule::NoUnsafeFinally, finally::unsafe_finally),
    (EslintRule::PreferSpread, spread::spread_calls),
    (
        EslintRule::NoConstantCondition,
        constant_condition::constant_conditions,
    ),
    (
        EslintRule::NoConstantBinaryExpression,
        constant_binary::constant_binary_expressions,
    ),
    (EslintRule::NoConstAssign, assignments::constant_assignments),
    (EslintRule::NoClassAssign, assignments::class_assignments),
    (EslintRule::NoImportAssign, assignments::import_assignments),
    (EslintRule::NoGlobalAssign, assignments::global_assignments),
    (
        EslintRule::NoShadowRestrictedNames,
        restricted::restricted_shadows,
    ),
    (EslintRule::NoUnassignedVars, restricted::unassigned_variables),
    (EslintRule::ValidTypeof, comparisons::invalid_typeof_comparisons),
    (EslintRule::NoEmptyPattern, arrays::empty_patterns),
    (EslintRule::NoSparseArrays, arrays::sparse_arrays),
    (EslintRule::RequireYield, blocks::generators_without_yield),
    (EslintRule::NoUselessCatch, blocks::useless_catches),
    (
        EslintRule::NoCompareNegZero,
        comparisons::negative_zero_comparisons,
    ),
    (
        EslintRule::NoAsyncPromiseExecutor,
        blocks::async_promise_executors,
    ),
    (EslintRule::UseIsnan, comparisons::nan_comparisons),
    (EslintRule::NoUnusedLabels, blocks::unused_labels),
    (EslintRule::NoSelfAssign, self_assign::self_assignments),
    (EslintRule::NoSetterReturn, accessors::setter_returns),
    (EslintRule::GetterReturn, accessors::getter_returns),
    (EslintRule::NoLossOfPrecision, numbers::precision_losses),
    (
        EslintRule::NoUnexpectedMultiline,
        multiline::unexpected_multilines,
    ),
    (
        EslintRule::NoUnusedPrivateClassMembers,
        private_members::unused_private_members,
    ),
    (EslintRule::NoControlRegex, regexes::control_characters_in_regexes),
    (EslintRule::ConstructorSuper, super_calls::constructor_supers),
    (EslintRule::NoThisBeforeSuper, super_calls::this_before_supers),
    (EslintRule::NoUndef, undefined_names::undefined_names),
    (
        EslintRule::NoUnsafeOptionalChaining,
        optional_chains::unsafe_optional_chains,
    ),
    (
        EslintRule::NoNonNullAssertedOptionalChain,
        optional_chains::non_null_optional_chains,
    ),
    (EslintRule::PreserveCaughtError, errors::lost_caught_errors),
    (EslintRule::NoExtraBooleanCast, casts::extra_boolean_casts),
    (EslintRule::NoNamespace, typescript::namespaces),
    (EslintRule::NoArrayConstructor, typescript::array_constructors),
    (EslintRule::NoUnreachable, unreachable::unreachable_code),
    (EslintRule::NoFallthrough, fallthrough::fallthroughs),
    (
        EslintRule::NoUselessAssignment,
        useless_assignment::useless_assignments,
    ),
    (EslintRule::NoInvalidRegexp, regex_rules::invalid_regexes),
    (
        EslintRule::NoEmptyCharacterClass,
        regex_rules::empty_character_classes,
    ),
    (EslintRule::NoRegexSpaces, regex_rules::repeated_regex_spaces),
    (
        EslintRule::NoMisleadingCharacterClass,
        misleading_classes::misleading_character_classes,
    ),
    (
        EslintRule::NoUselessBackreference,
        regex_rules::useless_backreferences,
    ),
    (
        EslintRule::NoIrregularWhitespace,
        irregular_whitespace::irregular_whitespace,
    ),
    (EslintRule::ForDirection, for_direction::wrong_for_directions),
    (EslintRule::NoDeleteVar, core_recommended::deleted_variables),
    (EslintRule::NoDupeArgs, core_recommended::duplicate_arguments),
    (
        EslintRule::NoDupeClassMembers,
        core_recommended::duplicate_class_members,
    ),
    (
        EslintRule::NoEmptyStaticBlock,
        core_recommended::empty_static_blocks,
    ),
    (EslintRule::NoExAssign, assignments::caught_error_assignments),
    (
        EslintRule::NoNewNativeNonconstructor,
        core_recommended::new_native_nonconstructors,
    ),
    (
        EslintRule::NoNonoctalDecimalEscape,
        core_recommended::nonoctal_escapes,
    ),
    (EslintRule::NoObjCalls, core_recommended::object_calls),
    (EslintRule::NoOctal, core_recommended::octal_literals),
    (EslintRule::NoUnsafeNegation, core_recommended::unsafe_negations),
    (EslintRule::NoWith, core_recommended::with_statements),
    (
        EslintRule::NoDuplicateEnumValues,
        typescript_recommended::duplicate_enum_values,
    ),
    (
        EslintRule::NoExtraNonNullAssertion,
        typescript_recommended::extra_non_null_assertions,
    ),
    (EslintRule::NoMisusedNew, typescript_recommended::misused_new),
    (
        EslintRule::NoUnnecessaryTypeConstraint,
        typescript_recommended::unnecessary_type_constraints,
    ),
    (
        EslintRule::NoUnsafeDeclarationMerging,
        typescript_recommended::unsafe_declaration_merging,
    ),
    (
        EslintRule::PreferAsConst,
        typescript_recommended::literal_type_repetitions,
    ),
    (
        EslintRule::PreferNamespaceKeyword,
        typescript_recommended::module_keywords,
    ),
];

#[derive(Debug, Clone, Copy)]
pub struct SourceFile<'source> {
    pub source: &'source [u8],
    pub declaration_file: bool,
}

pub struct Context<'tree, 'source> {
    pub source: &'source [u8],
    pub nodes: Vec<Node<'tree>>,
    pub root: Node<'tree>,
    pub declaration_file: bool,
    pub scopes: OnceCell<ScopeTree<'tree>>,
    pub paths: OnceCell<Flow<'tree>>,
}

impl<'tree> Context<'tree, '_> {
    pub fn of_kind<'context>(
        &'context self,
        kinds: &'context [&str],
    ) -> impl Iterator<Item = Node<'tree>> + 'context {
        self.nodes
            .iter()
            .copied()
            .filter(move |node| kinds.contains(&node.kind()))
    }

    // Las llamadas con lista de argumentos: no cuenta una etiqueta de plantilla (`tag`).
    pub fn plain_calls(&self) -> impl Iterator<Item = Node<'tree>> + '_ {
        self.of_kind(&[nodes::CALL]).filter(|call| {
            call.child_by_field_name(nodes::ARGUMENTS_FIELD)
                .is_some_and(|arguments| arguments.kind() == nodes::ARGUMENTS)
        })
    }

    pub fn text(&self, node: Node<'_>) -> &str {
        node.utf8_text(self.source).unwrap_or_default()
    }

    pub fn paths(&self) -> &Flow<'tree> {
        self.paths.get_or_init(|| paths::flow(self.root, self.source))
    }

    pub fn scopes(&self) -> &ScopeTree<'tree> {
        self.scopes.get_or_init(|| {
            let mut tree = ScopeTree::analyze(self.root, self.source);
            unused::mark_ambient_declarations(&mut tree, self.root, self.source, self.declaration_file);
            unused::mark_loop_returns(&mut tree, self.root, self.source);
            tree
        })
    }
}

pub fn reported(root: Node<'_>, file: SourceFile<'_>, limits: &Limits) -> Vec<LintFinding> {
    let enabled = |rule: EslintRule| limits.get(RuleId::Eslint(rule)).is_some();
    if !EslintRule::ALL.into_iter().any(enabled) {
        return Vec::new();
    }
    if !root.has_error() {
        return checked(root, file, &enabled);
    }
    repair::reparsed(root, file.source)
        .map_or_else(Vec::new, |tree| checked(tree.root_node(), file, &enabled))
}

fn checked(root: Node<'_>, file: SourceFile<'_>, enabled: &dyn Fn(EslintRule) -> bool) -> Vec<LintFinding> {
    let context = Context {
        source: file.source,
        nodes: descendants(root),
        root,
        declaration_file: file.declaration_file,
        scopes: OnceCell::new(),
        paths: OnceCell::new(),
    };
    if context.nodes.iter().any(|node| repair::is_flow_syntax(*node)) {
        return Vec::new();
    }
    let mut findings: Vec<LintFinding> = CHECKS
        .iter()
        .filter(|(rule, _)| enabled(*rule))
        .flat_map(|(_, check)| check(&context))
        .collect();
    findings.sort_by_key(|finding| (finding.line, finding.column));
    findings
}

fn report(rule: EslintRule, position: Node<'_>, subject: &str) -> LintFinding {
    finding(LintKind::Eslint(rule), position, subject, None)
}

fn report_with_fix(rule: EslintRule, position: Node<'_>, subject: &str, fix: Fix) -> LintFinding {
    finding(LintKind::Eslint(rule), position, subject, Some(fix))
}

#[cfg(test)]
mod tests;
