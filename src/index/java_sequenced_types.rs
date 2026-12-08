use super::java::{JavaSummary, Position, lint_at};
use super::java_import_shadow_rule::qualified_candidates;
use crate::jvm::library::Library;
use crate::lint::LintFinding;
use crate::lint::java_sequenced_collection::{SequencedCandidate, is_sequenced_name};
use crate::rules::JavaRule;

const QUALIFIER_SEPARATOR: char = '.';

// `SequencedCollectionMethodCanBeUsed` cuando el receptor se declara con un tipo que no está en las
// tablas de la regla por archivo: se busca la clase en las dependencias, por los imports y el
// paquete, y vale si alguno de sus padres es una lista (o una colección secuenciada).
pub fn sequenced_on_library_types(library: &Library, summary: &JavaSummary) -> Vec<LintFinding> {
    summary
        .sequenced_candidates
        .iter()
        .filter(|candidate| is_sequenced_in_library(library, summary, candidate))
        .map(|candidate| {
            lint_at(
                JavaRule::SequencedCollectionMethod,
                &Position {
                    line: candidate.line,
                    column: candidate.column,
                },
                candidate.method.clone(),
            )
        })
        .collect()
}

fn is_sequenced_in_library(library: &Library, summary: &JavaSummary, candidate: &SequencedCandidate) -> bool {
    written_candidates(summary, &candidate.type_name)
        .into_iter()
        .find(|qualified| library.class_or_jdk(qualified).is_some())
        .is_some_and(|qualified| {
            library.supertypes(&qualified).iter().any(|supertype| {
                let simple = supertype.rsplit(QUALIFIER_SEPARATOR).next().unwrap_or(supertype);
                is_sequenced_name(simple, candidate.needs_list)
            })
        })
}

fn written_candidates(summary: &JavaSummary, written: &str) -> Vec<String> {
    let (first, rest) = written
        .split_once(QUALIFIER_SEPARATOR)
        .map_or((written, None), |(first, rest)| (first, Some(rest)));
    let with_rest = |prefix: String| {
        rest.map_or_else(
            || prefix.clone(),
            |rest| format!("{prefix}{QUALIFIER_SEPARATOR}{rest}"),
        )
    };
    let mut found: Vec<String> = qualified_candidates(summary, first)
        .into_iter()
        .map(with_rest)
        .collect();
    found.push(written.to_owned());
    found
}
