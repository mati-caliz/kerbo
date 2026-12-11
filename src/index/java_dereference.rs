use super::java::{Declaration, JavaSummary, NullInference, Position, Purity, lint_at};
use super::java_chain_walk::{ArgumentAncestors, chain_class, nullable_steps};
use super::java_forwarded_returns::{forwards_null, present_for_present};
use super::java_inherited_returns::overrides_nullable;
use super::java_lambda_parameters::lambda_parameter_class;
use super::java_member_types::{follow_fields, member_type, unresolved};
use super::java_method_lookup::first_owner_declarations;
use super::java_method_lookup::lineage_methods;
use super::java_null_arguments::{non_null_parameter, reaches};
use super::java_nullness::{ProjectTypes, Resolved, project_lineage, resolve};
use super::java_reference_unboxing::unboxed_references;
use super::java_variable_returns::substituted_return;
use crate::jvm::library::Library;
use crate::lint::LintFinding;
use crate::lint::java_calls::{Arity, Body, ReturnType};
use crate::lint::java_chains::{Chain, ChainRoot, ChainStep};
use crate::lint::java_null_inference::NullArgument;
use crate::lint::java_nullable_fields::ReturnNullness;
use crate::lint::java_owner::OwnerKind;
use crate::lint::java_receivers::simple_type_name;
use crate::rules::JavaRule;

const QUALIFIER_SEPARATOR: char = '.';
const CLASS_TYPE: &str = "Class";

// Calca el DataFlowIssue de IntelliJ en sus dos formas sin flujo entre métodos: en una cadena de
// llamadas, un paso que la librería declara `@Nullable` seguido de otra llamada sobre su resultado
// (`respuesta.getBody().error()`), y una variable asignada desde una llamada `@Nullable` usada sin
// chequeo en algún camino (`Cache cache = manager.getCache(nombre); cache.clear();`).
pub fn nullable_dereferences(
    types: &ProjectTypes<'_>,
    library: &Library,
    summary: &JavaSummary,
) -> Vec<LintFinding> {
    let mut findings: Vec<LintFinding> = summary
        .chains
        .iter()
        .flat_map(|chain| {
            let nullable = nullable_steps(types, library, summary, chain);
            let last_dereferenced = chain
                .dereferenced_at
                .zip(chain.steps.last())
                .filter(|(_, last)| {
                    nullable.len() == chain.steps.len()
                        && nullable.last() == Some(&true)
                        && !known_not_null(types, library, summary, last)
                })
                .map(|((line, column), last)| report(line, column, &last.name));
            chain
                .steps
                .windows(2)
                .zip(nullable.iter().copied())
                .filter_map(|(pair, is_nullable)| match pair {
                    [step, next] if is_nullable && !known_not_null(types, library, summary, step) => {
                        Some(report(next.line, next.column, &next.name))
                    }
                    _ => None,
                })
                .chain(last_dereferenced)
                .collect::<Vec<_>>()
        })
        .collect();
    findings.extend(unboxed_arguments(types, library, summary));
    findings.extend(unboxed_references(types, library, summary));
    for flow in &summary.null_flows {
        if reaches(types, library, summary, flow) {
            findings.extend(
                flow.dereferences
                    .iter()
                    .map(|used| report(used.line, used.column, &used.name)),
            );
        }
    }
    findings.sort_by_key(|finding| (finding.line, finding.column));
    findings.dedup_by_key(|finding| (finding.line, finding.column));
    findings
}

// Si el último paso de la cadena, resuelto entero, puede devolver null.
pub(super) fn may_return_null(
    types: &ProjectTypes<'_>,
    library: &Library,
    summary: &JavaSummary,
    chain: &Chain,
) -> bool {
    let nullable = nullable_steps(types, library, summary, chain);
    (nullable.len() == chain.steps.len()
        && nullable.last() == Some(&true)
        && !present_for_present(types, library, summary, chain))
        || forwards_null(types, library, summary, chain)
}

// Si antes se chequeó contra null o se pasó a un parámetro que no puede ser null.
pub(super) fn known_not_null(
    types: &ProjectTypes<'_>,
    library: &Library,
    summary: &JavaSummary,
    step: &ChainStep,
) -> bool {
    step.checked
        || step
            .passed_before
            .iter()
            .any(|argument| non_null_parameter(types, library, summary, argument).is_some())
}

// Una llamada que puede devolver null pasada a un parámetro primitivo de un método del proyecto se
// desempaqueta (`quitar(replica, cola.poll())`): todas las sobrecargas que la pueden recibir lo
// declaran primitivo.
fn unboxed_arguments(types: &ProjectTypes<'_>, library: &Library, summary: &JavaSummary) -> Vec<LintFinding> {
    summary
        .chains
        .iter()
        .filter_map(|chain| {
            let argument = chain.passed_as.as_deref()?;
            let last = chain.steps.last()?;
            let unboxed = takes_primitive(types, library, summary, argument)
                && may_return_null(types, library, summary, chain)
                && !known_not_null(types, library, summary, last);
            unboxed.then(|| report(argument.line, argument.column, &last.name))
        })
        .collect()
}

fn takes_primitive(
    types: &ProjectTypes<'_>,
    library: &Library,
    summary: &JavaSummary,
    argument: &NullArgument,
) -> bool {
    first_owner_declarations((types, library), summary, argument, |_, declaration| {
        let fixed = declaration.arity == Arity::Fixed && declaration.parameters.len() == argument.arity;
        fixed
            .then(|| declaration.parameters.get(argument.index))
            .flatten()
            .map(|parameter| !parameter.accepts_null)
    })
    .is_some_and(|primitive| primitive.iter().all(|is_primitive| *is_primitive))
}

pub(super) fn report(line: usize, column: usize, name: &str) -> LintFinding {
    lint_at(
        JavaRule::DataFlowIssue,
        &Position { line, column },
        format!("{name}()"),
    )
}

// El tipo de la raíz: el de la variable, la clase, o el de una constante importada con
// `import static` (`OS_NAME.value()`), que es un valor de su enum o un campo estático.
pub(super) fn resolve_root(
    types: &ProjectTypes<'_>,
    library: &Library,
    summary: &JavaSummary,
    root: &ChainRoot,
) -> Resolved {
    match root {
        ChainRoot::Instance(written) => resolve(types, library, summary, written),
        ChainRoot::Class(written) => imported_constant(types, library, summary, written)
            .unwrap_or_else(|| resolve(types, library, summary, written)),
        ChainRoot::Member { owners, fields } => member_type(types, library, summary, (owners, fields)),
        ChainRoot::Returned(chain) => chain_class(types, library, summary, chain).unwrap_or_else(unresolved),
        ChainRoot::LambdaParameter { slot, position } => {
            lambda_parameter_class(types, library, summary, (slot, *position)).unwrap_or_else(unresolved)
        }
        ChainRoot::Field { of, fields } => {
            follow_fields(types, library, resolve_root(types, library, summary, of), fields)
        }
    }
}

fn imported_constant(
    types: &ProjectTypes<'_>,
    library: &Library,
    summary: &JavaSummary,
    name: &str,
) -> Option<Resolved> {
    if types.is_declared(name) {
        return None;
    }
    let imported_from = summary.static_imports.iter().find_map(|path| {
        let (owner, member) = path.rsplit_once(QUALIFIER_SEPARATOR)?;
        (member == name).then_some(owner)
    })?;
    let Resolved::Project(owner) = resolve(types, library, summary, imported_from) else {
        return None;
    };
    if let Some((declaring, field)) = types.field_of(&owner, name) {
        return field
            .is_static
            .then(|| resolve(types, library, declaring, &field.type_name));
    }
    let is_enum = types
        .declarations_of(&owner)
        .any(|(_, declaration)| declaration.owner.kind == OwnerKind::Enum);
    is_enum.then_some(Resolved::Project(owner))
}

// Un paso que va a un método del proyecto (de la clase o de las de arriba en el proyecto): es
// `@Nullable` si lo declara así, o si IntelliJ lo infiere: devuelve `null` en algún `return` y
// nadie puede redefinirlo. Sigue por
// el tipo que declara, si todas las sobrecargas dicen el mismo. Como Java, una sobrecarga de aridad
// fija gana a una varargs, y la que declara justo el tipo conocido de cada argumento gana al resto.
pub(super) fn project_step(
    types: &ProjectTypes<'_>,
    library: &Library,
    owner: &str,
    (step, arguments): (&ChainStep, &[ArgumentAncestors]),
) -> Option<(bool, Option<Resolved>)> {
    let candidates = accepting_arguments(project_candidates(types, library, owner, step)?, arguments);
    let remembered = step.dereferenced
        && candidates
            .iter()
            .all(|(_, declaration)| declaration.purity == Purity::Pure);
    let is_nullable = !remembered
        && candidates.iter().all(|(_, declaration)| {
            declaration.return_nullness == ReturnNullness::Nullable
                || (declaration.inference == NullInference::ClosedReturnsNull
                    && declaration.body == Body::Written)
                || returns_nullable_field(types, library, declaration)
                || overrides_nullable(types, library, declaration)
        });
    let mut returned = candidates.iter().map(|(declaring, declaration)| {
        (declaration.return_type == ReturnType::Reference).then(|| {
            substituted_return(types, library, owner, (declaring, declaration))
                .unwrap_or_else(|| resolve(types, library, declaring, &declaration.returned))
        })
    });
    let first = returned.next().flatten();
    let same = returned.all(|other| other == first);
    Some((is_nullable, first.filter(|_| same)))
}

// Las sobrecargas del método del proyecto que el paso puede llamar, en la clase más cercana de las
// de arriba que lo declara.
pub(super) fn project_candidates<'summary>(
    types: &ProjectTypes<'summary>,
    library: &Library,
    owner: &str,
    step: &ChainStep,
) -> Option<Vec<(&'summary JavaSummary, &'summary Declaration)>> {
    let found = lineage_methods(types, library, owner, step)?;
    let fixed: Vec<_> = found
        .iter()
        .copied()
        .filter(|(_, declaration)| declaration.arity == Arity::Fixed)
        .collect();
    let preferred = if fixed.is_empty() { found } else { fixed };
    let taking_classes: Vec<_> = preferred
        .iter()
        .copied()
        .filter(|(_, declaration)| declares_class_parameters(declaration, &step.class_arguments))
        .collect();
    let fitting = if taking_classes.is_empty() {
        preferred
    } else {
        taking_classes
    };
    let exact: Vec<_> = fitting
        .iter()
        .copied()
        .filter(|(_, declaration)| declares_argument_types(declaration, &step.argument_types))
        .collect();
    let chosen = if exact.is_empty() { fitting } else { exact };
    Some(chosen)
}

// Un getter simple de un campo `@Nullable` de su clase (o de una de arriba): IntelliJ lee la llamada
// como el campo, aunque el método se pueda redefinir.
fn returns_nullable_field(types: &ProjectTypes<'_>, library: &Library, declaration: &Declaration) -> bool {
    declaration.returned_field.as_ref().is_some_and(|field| {
        project_lineage(types, library, &declaration.owner.name)
            .iter()
            .find_map(|class| types.field_of(class, field))
            .is_some_and(|(_, declared)| declared.is_nullable)
    })
}

// `lista.get(Monitor.class)` va a `get(Class<U>)` y no a `get(int)`.
fn declares_class_parameters(declaration: &Declaration, class_arguments: &[usize]) -> bool {
    class_arguments.iter().all(|position| {
        declaration
            .parameters
            .get(*position)
            .is_some_and(|parameter| parameter.type_name == CLASS_TYPE)
    })
}

fn declares_argument_types(declaration: &Declaration, argument_types: &[Option<String>]) -> bool {
    argument_types.iter().enumerate().all(|(index, known)| {
        let parameter = declaration
            .parameters
            .get(index)
            .or_else(|| declaration.parameters.last());
        known
            .as_ref()
            .zip(parameter)
            .is_none_or(|(argument, parameter)| parameter.type_name == *argument)
    })
}

// Las sobrecargas cuyo parámetro acepta el tipo de cada argumento conocido; si ninguna, todas.
fn accepting_arguments<'summary>(
    candidates: Vec<(&'summary JavaSummary, &'summary Declaration)>,
    arguments: &[ArgumentAncestors],
) -> Vec<(&'summary JavaSummary, &'summary Declaration)> {
    let accepting: Vec<_> = candidates
        .iter()
        .copied()
        .filter(|(_, declaration)| {
            arguments.iter().all(|(position, classes)| {
                declaration
                    .parameters
                    .get(*position)
                    .is_none_or(|parameter| classes.contains(&simple_type_name(&parameter.type_name)))
            })
        })
        .collect();
    if accepting.is_empty() {
        candidates
    } else {
        accepting
    }
}
