mod commands;
mod common_commands;
mod context;
mod dialect;
mod directives;
mod environment;
mod flow;
mod named_descriptor;
mod parameters;
mod pattern_scan;
mod pseudo_glob;
mod quoting;
mod rc_file;
mod repair;
mod rules;
mod severity;
mod syntax;
mod test_expression;
mod variables;
mod word_expansion;
mod word_pieces;
mod word_scan;
mod words;

use std::collections::HashMap;
use std::fs::File;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;
use std::path::Path;

use tree_sitter::{Node, Parser};

use crate::analysis::{ParseFailed, SourceUnit};
use crate::deploy::Violation;
use crate::language::Language;
use crate::limits::Preset;
use crate::rules::{RuleId, ShellRule};
use crate::syntax::one_based;
use context::{Context, Finding, Origin};
use dialect::{Dialect, Interpreter, interpreter};
pub use directives::Coverage;
use directives::Directives;
pub use rc_file::{RC_FILE_NAMES, disables_something_new, split_disabled_by_rc};
use severity::Severity;

const SHELL_EXTENSIONS: &[&str] = &["sh", "bash"];
const SHEBANG_PROBE_BYTES: u64 = 256;
const LINE_FEED: char = '\n';
const CARRIAGE_RETURN: char = '\r';
const SHEBANG: &str = "#!";
const NO_SHELL_DEFAULTS: ShellDefaults = ShellDefaults {
    by_extension: None,
    by_rc_file: None,
};

#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq)]
struct ShellDefaults {
    by_extension: Option<Dialect>,
    by_rc_file: Option<Dialect>,
}

pub fn detect(path: &Path) -> Option<Language> {
    let is_shell = path.extension().map_or_else(
        || has_shell_shebang(path),
        |extension| {
            extension
                .to_str()
                .is_some_and(|extension| SHELL_EXTENSIONS.contains(&extension))
        },
    );
    is_shell.then_some(Language::Shell)
}

fn has_shell_shebang(path: &Path) -> bool {
    let mut probe = String::new();
    let read = File::open(path).and_then(|file| file.take(SHEBANG_PROBE_BYTES).read_to_string(&mut probe));
    if read.is_err() && probe.is_empty() {
        return false;
    }
    let first_line = probe.split(LINE_FEED).next().unwrap_or_default();
    matches!(
        interpreter(first_line.trim_end_matches(CARRIAGE_RETURN)),
        Interpreter::Named(Some(
            Dialect::Sh | Dialect::Bash | Dialect::Dash | Dialect::Busybox
        ))
    )
}

pub fn analyze(parser: &mut Parser, unit: SourceUnit<'_>) -> Option<Result<Vec<Violation>, ParseFailed>> {
    (unit.language == Language::Shell).then(|| {
        let defaults = unit.path.map_or(NO_SHELL_DEFAULTS, shell_defaults);
        let blanked = repair::blank_backtick_comments(unit.source);
        let source = blanked.as_deref().unwrap_or(unit.source);
        let tree = parser.parse(source, None).ok_or(ParseFailed)?;
        let line_starts = repair::glued_backslash_lines(tree.root_node(), source);
        if !line_starts.is_empty() {
            let indented = repair::indent_lines(source, &line_starts);
            return Ok(source_violations(parser, &indented.source, defaults)?
                .into_iter()
                .map(|violation| repair::restore(violation, &indented, source))
                .collect());
        }
        tree_violations(parser, tree.root_node(), source, defaults)
    })
}

fn source_violations(
    parser: &mut Parser,
    source: &[u8],
    defaults: ShellDefaults,
) -> Result<Vec<Violation>, ParseFailed> {
    let tree = parser.parse(source, None).ok_or(ParseFailed)?;
    tree_violations(parser, tree.root_node(), source, defaults)
}

fn tree_violations(
    parser: &mut Parser,
    root: Node<'_>,
    source: &[u8],
    defaults: ShellDefaults,
) -> Result<Vec<Violation>, ParseFailed> {
    if !root.has_error() {
        return parsed_violations(parser, root, source, defaults);
    }
    let Some(requoted) = repair::double_quote_globbed_strings(source) else {
        return Ok(Vec::new());
    };
    let requoted_tree = parser.parse(&requoted.source, None).ok_or(ParseFailed)?;
    if requoted_tree.root_node().has_error() {
        return Ok(Vec::new());
    }
    Ok(
        parsed_violations(parser, requoted_tree.root_node(), &requoted.source, defaults)?
            .into_iter()
            .map(|violation| repair::restore(violation, &requoted, source))
            .collect(),
    )
}

fn parsed_violations(
    parser: &mut Parser,
    root: Node<'_>,
    source: &[u8],
    defaults: ShellDefaults,
) -> Result<Vec<Violation>, ParseFailed> {
    if repair::has_swallowed_lines(root) {
        return Ok(Vec::new());
    }
    if !repair::has_dangling_dollar(root, source) {
        return Ok(violations(root, source, defaults));
    }
    let repaired = repair::brace_mid_word_expansions(source);
    let repaired_tree = parser.parse(&repaired.source, None).ok_or(ParseFailed)?;
    let repaired_root = repaired_tree.root_node();
    if repaired_root.has_error()
        || repair::has_swallowed_lines(repaired_root)
        || repair::has_dangling_dollar(repaired_root, &repaired.source)
    {
        return Ok(Vec::new());
    }
    Ok(violations(repaired_root, &repaired.source, defaults)
        .into_iter()
        .map(|violation| repair::restore(violation, &repaired, source))
        .collect())
}

pub fn analysis_context(language: Language, path: &Path) -> Option<u64> {
    (language == Language::Shell).then(|| {
        let mut hasher = DefaultHasher::new();
        shell_defaults(path).hash(&mut hasher);
        hasher.finish()
    })
}

fn shell_defaults(path: &Path) -> ShellDefaults {
    ShellDefaults {
        by_extension: path
            .extension()
            .and_then(|extension| extension.to_str())
            .and_then(Dialect::from_extension),
        by_rc_file: rc_file::find(path)
            .and_then(|rc_file| rc_file.shell)
            .as_deref()
            .and_then(Dialect::from_executable),
    }
}

fn violations(root: Node<'_>, source: &[u8], defaults: ShellDefaults) -> Vec<Violation> {
    let directives = Directives::read(root, source);
    let Some(context) = context(root, source, &directives, defaults) else {
        return Vec::new();
    };
    let mut found: Vec<Finding> = rules::check(&context)
        .into_iter()
        .map(|finding| at_token(finding, source))
        .collect();
    found.sort_by_key(|finding| (finding.point.row, finding.point.column));
    found
        .into_iter()
        .map(|finding| Violation {
            rule: RuleId::Shell(finding.rule),
            line: one_based(finding.point.row),
            column: one_based(finding.point.column),
            subject: finding.subject,
            fix: finding.fix,
        })
        .collect()
}

fn context<'tree, 'source>(
    root: Node<'tree>,
    source: &'source [u8],
    directives: &Directives,
    defaults: ShellDefaults,
) -> Option<Context<'tree, 'source>> {
    let text = std::str::from_utf8(source).unwrap_or_default();
    let first_line = text.split(LINE_FEED).next().unwrap_or_default();
    let first_line = first_line.trim_end_matches(CARRIAGE_RETURN);
    let shebang = first_line.strip_prefix(SHEBANG).map(str::trim_start);
    let overridden = directives
        .shell
        .as_deref()
        .and_then(Dialect::from_executable)
        .or(defaults.by_rc_file);
    let dialect = match (overridden, interpreter(first_line)) {
        (None, Interpreter::Unsupported) => return None,
        (Some(dialect), _) | (None, Interpreter::Named(Some(dialect))) => dialect,
        (None, Interpreter::Named(None) | Interpreter::Missing) => {
            defaults.by_extension.unwrap_or(Dialect::Bash)
        }
    };
    let origin = Origin {
        dialect,
        shebang,
        shell_specified: directives.shell.is_some()
            || defaults.by_rc_file.is_some()
            || defaults.by_extension.is_some(),
    };
    Some(Context::new(root, source, &origin))
}

// SC2157 apunta al texto literal de la palabra, que puede empezar con un espacio.
const AT_LITERAL_START: &[ShellRule] = &[
    ShellRule::Sc2148,
    ShellRule::Sc2157,
    ShellRule::Sc2192,
    ShellRule::Sc1003,
    ShellRule::Sc1007,
];

fn at_token(finding: Finding, source: &[u8]) -> Finding {
    if AT_LITERAL_START.contains(&finding.rule) {
        return finding;
    }
    let (byte, point) = syntax::token_start(finding.byte, finding.point, source);
    Finding {
        byte,
        point,
        subject: finding.subject.trim_start().to_owned(),
        ..finding
    }
}

pub fn relaxed_by(preset: Preset) -> Vec<RuleId> {
    let relaxed: &[Severity] = match preset {
        Preset::Strict => &[],
        Preset::Recommended => &[Severity::Style],
        Preset::Minimal => &[Severity::Style, Severity::Info],
    };
    ShellRule::ALL
        .into_iter()
        .filter(|rule| relaxed.contains(&severity::severity(*rule)))
        .map(RuleId::Shell)
        .collect()
}

pub fn directive_coverage(source: &str) -> HashMap<usize, Coverage> {
    let mut parser = Parser::new();
    if parser.set_language(&tree_sitter_bash::LANGUAGE.into()).is_err() {
        return HashMap::new();
    }
    let blanked = repair::blank_backtick_comments(source.as_bytes());
    let parsed = blanked.as_deref().unwrap_or(source.as_bytes());
    let Some(tree) = parser.parse(parsed, None) else {
        return HashMap::new();
    };
    let line_starts = repair::glued_backslash_lines(tree.root_node(), parsed);
    if line_starts.is_empty() {
        return Directives::read(tree.root_node(), parsed).coverage;
    }
    let indented = repair::indent_lines(parsed, &line_starts);
    parser
        .parse(&indented.source, None)
        .map_or_else(HashMap::new, |indented_tree| {
            Directives::read(indented_tree.root_node(), &indented.source).coverage
        })
}

pub fn disables(code: &str, rule: RuleId) -> bool {
    directives::disables(code, rule.as_str())
}

#[cfg(test)]
mod fixture_tests;
#[cfg(test)]
mod tests;
