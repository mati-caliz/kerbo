use super::{Advisory, RuleText};

pub fn paired_text<Rule: Copy + PartialEq>(
    rule: Rule,
    tables: &[&[(Rule, RuleText)]],
    unknown: RuleText,
) -> RuleText {
    tables
        .iter()
        .flat_map(|table| table.iter())
        .find(|(candidate, _)| *candidate == rule)
        .map_or(unknown, |(_, text)| *text)
}

pub fn advisory_aliases(advisory: &Advisory) -> String {
    if advisory.aliases.is_empty() {
        String::new()
    } else {
        format!(" ({})", advisory.aliases.join(", "))
    }
}

macro_rules! code_rule_texts {
    () => {
        pub fn rule_text(rule: $crate::rules::RuleId) -> $crate::i18n::catalog::RuleText {
            match rule {
                $crate::rules::RuleId::FileLength => FILE_LENGTH,
                $crate::rules::RuleId::FunctionLength => FUNCTION_LENGTH,
                $crate::rules::RuleId::CyclomaticComplexity => CYCLOMATIC_COMPLEXITY,
                $crate::rules::RuleId::CognitiveComplexity => COGNITIVE_COMPLEXITY,
                $crate::rules::RuleId::ParameterCount => PARAMETER_COUNT,
                $crate::rules::RuleId::SuppressionAdded => SUPPRESSION_ADDED,
                $crate::rules::RuleId::TestDisabled => TEST_DISABLED,
                $crate::rules::RuleId::TestRemoved => TEST_REMOVED,
                $crate::rules::RuleId::NestingDepth => NESTING_DEPTH,
                $crate::rules::RuleId::MagicNumber => MAGIC_NUMBER,
                $crate::rules::RuleId::ShortName => SHORT_NAME,
                $crate::rules::RuleId::DuplicateCode => DUPLICATE_CODE,
                $crate::rules::RuleId::CommentedCode => COMMENTED_CODE,
                $crate::rules::RuleId::TypeEscape => TYPE_ESCAPE,
                $crate::rules::RuleId::UnusedImport => UNUSED_IMPORT,
                $crate::rules::RuleId::RedundantImport => REDUNDANT_IMPORT,
                $crate::rules::RuleId::StarImport => STAR_IMPORT,
                $crate::rules::RuleId::RedundantModifier => REDUNDANT_MODIFIER,
                $crate::rules::RuleId::FinalParameter => FINAL_PARAMETER,
                $crate::rules::RuleId::FinalClass => FINAL_CLASS,
                $crate::rules::RuleId::CommittedSecret => security::COMMITTED_SECRET,
                $crate::rules::RuleId::VulnerableDependency => security::VULNERABLE_DEPENDENCY,
                $crate::rules::RuleId::Migration(rule) => deploy::migration(rule),
                $crate::rules::RuleId::Dockerfile(rule) => dockerfile::dockerfile(rule),
                $crate::rules::RuleId::Compose(rule) => deploy::compose(rule),
                $crate::rules::RuleId::Python(rule) => python::python(rule),
                $crate::rules::RuleId::Eslint(rule) => eslint::eslint(rule),
                $crate::rules::RuleId::Shell(rule) => shell::shell(rule),
                $crate::rules::RuleId::Go(rule) => go::go(rule),
                $crate::rules::RuleId::Java(rule) => java::java(rule),
                $crate::rules::RuleId::Taint(rule) => taint::taint(rule),
            }
        }
    };
}

macro_rules! message_text {
    ($catalog:expr, $message:expr, { $($arms:tt)* }) => {
        match $message {
            $crate::i18n::catalog::Message::Lint { kind, subject } => $catalog.lint(*kind, subject),
            $crate::i18n::catalog::Message::Cheat(cheat) => $catalog.cheat(cheat),
            $crate::i18n::catalog::Message::CommittedSecret(leak) => security::secret(leak),
            $crate::i18n::catalog::Message::VulnerableDependency(advisory) => security::advisory(advisory),
            $crate::i18n::catalog::Message::Rule(rule) => explanations::rule_text(*rule).description.to_owned(),
            $crate::i18n::catalog::Message::Violation { rule, subject } => {
                $crate::i18n::catalog::with_subject(explanations::rule_text(*rule).description, subject)
            }
            $($arms)*
        }
    };
}

macro_rules! lint_text {
    ($kind:expr, $subject:expr, { $($arms:tt)* }) => {
        match $kind {
            $crate::lint::LintKind::Eslint(rule) => {
                $crate::i18n::catalog::with_subject(eslint::eslint(rule).description, $subject)
            }
            $crate::lint::LintKind::Python(rule) => {
                $crate::i18n::catalog::with_subject(python::python(rule).description, $subject)
            }
            $crate::lint::LintKind::Go(rule) => $crate::i18n::catalog::with_subject(go::go(rule).description, $subject),
            $crate::lint::LintKind::Java(rule) => {
                $crate::i18n::catalog::with_subject(java::java(rule).description, $subject)
            }
            $crate::lint::LintKind::Taint(rule) => {
                $crate::i18n::catalog::with_subject(taint::taint(rule).description, $subject)
            }
            $crate::lint::LintKind::Javadoc(_, problem) => javadoc::tag_problem(problem, $subject),
            $($arms)*
        }
    };
}

macro_rules! problem_text {
    ($problem:expr, { $($arms:tt)* }) => {
        match $problem {
            $crate::i18n::catalog::Problem::Osv(problem) => security::problem(problem),
            $($arms)*
        }
    };
}

macro_rules! notice_text {
    ($notice:expr, { $($arms:tt)* }) => {
        match $notice {
            $crate::i18n::catalog::Notice::Summary(summary) => summarize(summary),
            $crate::i18n::catalog::Notice::Suppressed {
                path,
                line,
                rule,
                reason,
            } => fixes::suppressed(path, *line, *rule, reason),
            $crate::i18n::catalog::Notice::Fix(notice) => fixes::notice(notice),
            $crate::i18n::catalog::Notice::Format(notice) => fixes::format_notice(notice),
            $crate::i18n::catalog::Notice::OsvDatabaseSaved {
                ecosystem,
                advisories,
                path,
            } => security::database_saved(ecosystem, *advisories, path),
            $($arms)*
        }
    };
}

macro_rules! family_lookup {
    (migration) => {
        pub fn migration(rule: $crate::rules::MigrationRule) -> $crate::i18n::catalog::RuleText {
            MIGRATION_TEXTS
                .get(rule.position())
                .copied()
                .unwrap_or(UNKNOWN_MIGRATION)
        }
    };
    (eslint) => {
        mod checks;
        mod recommended;

        pub fn eslint(rule: $crate::rules::EslintRule) -> $crate::i18n::catalog::RuleText {
            $crate::i18n::catalog::paired_text(
                rule,
                &[
                    &TEXTS,
                    &checks::CHECK_TEXTS,
                    &recommended::RECOMMENDED_TEXTS,
                ],
                UNKNOWN,
            )
        }
    };
    (go) => {
        mod staticcheck;

        pub fn go(rule: $crate::rules::GoRule) -> $crate::i18n::catalog::RuleText {
            TEXTS.get(rule.position()).copied().unwrap_or_else(|| {
                $crate::i18n::catalog::paired_text(rule, &[&staticcheck::STATICCHECK_TEXTS], UNKNOWN)
            })
        }
    };
    (java) => {
        pub fn java(rule: $crate::rules::JavaRule) -> $crate::i18n::catalog::RuleText {
            super::javadoc::rule_text(rule)
                .or_else(|| super::java_inspections::rule_text(rule))
                .or_else(|| TEXTS.get(rule.position()).copied())
                .unwrap_or(UNKNOWN)
        }
    };
    (python) => {
        mod assorted_checks;
        mod checks;
        mod classic;
        mod formats;
        mod idioms;
        mod library_rules;
        mod mixed_checks;
        mod modern;
        mod plugin_rules;
        mod pylint_errors;
        mod small_checks;
        mod stub_rules;
        mod tail_checks;
        mod typing;
        mod upgrade_rules;

        pub fn python(rule: $crate::rules::PythonRule) -> $crate::i18n::catalog::RuleText {
            $crate::i18n::catalog::paired_text(
                rule,
                &[
                    &classic::CLASSIC_TEXTS,
                    &modern::MODERN_TEXTS,
                    &idioms::IDIOM_TEXTS,
                    &checks::CHECK_TEXTS,
                    &plugin_rules::PLUGIN_RULE_TEXTS,
                    &library_rules::LIBRARY_RULE_TEXTS,
                    &upgrade_rules::UPGRADE_RULE_TEXTS,
                    &stub_rules::STUB_RULE_TEXTS,
                    &pylint_errors::PYLINT_ERROR_TEXTS,
                    &assorted_checks::ASSORTED_CHECK_TEXTS,
                    &tail_checks::TAIL_CHECK_TEXTS,
                    &mixed_checks::MIXED_CHECK_TEXTS,
                    &small_checks::SMALL_CHECK_TEXTS,
                    &typing::TYPING_TEXTS,
                    &formats::FORMAT_TEXTS,
                ],
                UNKNOWN,
            )
        }
    };
    (shell) => {
        mod analytics;
        mod bashism_commands;
        mod bashisms;
        mod command_details;
        mod command_shapes;
        mod comparisons;
        mod control;
        mod flow_kinds;
        mod shell_builtins;
        mod shell_notes;
        mod structure;
        mod test_operands;
        mod tools;
        mod variable_flow;

        pub fn shell(rule: $crate::rules::ShellRule) -> $crate::i18n::catalog::RuleText {
            TEXTS.get(rule.position()).copied().unwrap_or_else(|| {
                $crate::i18n::catalog::paired_text(
                    rule,
                    &[
                        &bashisms::BASHISMS_TEXTS,
                        &bashism_commands::BASHISM_COMMANDS_TEXTS,
                        &tools::TOOLS_TEXTS,
                        &shell_builtins::SHELL_BUILTINS_TEXTS,
                        &analytics::ANALYTICS_TEXTS,
                        &shell_notes::SHELL_NOTES_TEXTS,
                        &flow_kinds::FLOW_KINDS_TEXTS,
                        &command_details::COMMAND_DETAILS_TEXTS,
                        &command_shapes::COMMAND_SHAPES_TEXTS,
                        &control::CONTROL_TEXTS,
                        &comparisons::COMPARISONS_TEXTS,
                        &structure::STRUCTURE_TEXTS,
                        &test_operands::TEST_OPERANDS_TEXTS,
                        &variable_flow::VARIABLE_FLOW_TEXTS,
                    ],
                    UNKNOWN,
                )
            })
        }
    };
}

pub(crate) use {code_rule_texts, family_lookup, lint_text, message_text, notice_text, problem_text};
