use super::java::{Declaration, JavaSummary};
use super::java_null_arguments::{accepts, project_owners};
use super::java_nullness::{ProjectTypes, project_lineage};
use crate::jvm::library::Library;
use crate::lint::java_chains::ChainStep;
use crate::lint::java_null_inference::NullArgument;

// Los métodos con el nombre y la cantidad de argumentos de la llamada que declara la primera clase
// del proyecto, subiendo desde `owner`, que tenga alguno.
pub(super) fn lineage_methods<'summary>(
    types: &ProjectTypes<'summary>,
    library: &Library,
    owner: &str,
    step: &ChainStep,
) -> Option<Vec<(&'summary JavaSummary, &'summary Declaration)>> {
    project_lineage(types, library, owner).iter().find_map(|class| {
        let found: Vec<_> = types
            .declarations_of(class)
            .filter(|(_, declaration)| {
                !declaration.is_constructor
                    && declaration.name == step.name
                    && accepts(declaration, step.arity)
            })
            .collect();
        (!found.is_empty()).then_some(found)
    })
}

// Lo que `pick` saca de los métodos del proyecto que reciben el argumento (mismo nombre, y
// constructor o no), en la primera clase dueña posible donde saca algo.
pub(super) fn first_owner_declarations<'summary, T>(
    (types, library): (&ProjectTypes<'summary>, &Library),
    summary: &JavaSummary,
    argument: &NullArgument,
    pick: impl Fn(&'summary JavaSummary, &'summary Declaration) -> Option<T>,
) -> Option<Vec<T>> {
    project_owners(types, library, summary, argument)
        .iter()
        .find_map(|owner| {
            let found: Vec<T> = types
                .declarations_of(owner)
                .filter(|(_, declaration)| {
                    declaration.is_constructor == argument.is_constructor && declaration.name == argument.name
                })
                .filter_map(|(declaring, declaration)| pick(declaring, declaration))
                .collect();
            (!found.is_empty()).then_some(found)
        })
}
