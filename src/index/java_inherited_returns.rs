use super::java::{Declaration, JavaSummary};
use super::java_library_arguments::NON_NULL_ANNOTATIONS;
use super::java_nullness::{ProjectTypes, Resolved, library_ancestors, project_lineage, supertypes_of};
use crate::jvm::library::Library;
use crate::jvm::method::Method;
use crate::lint::java_nullable_fields::ReturnNullness;

const QUALIFIER_SEPARATOR: char = '.';
const ANNOTATION_MARK: char = '@';
const NULLABLE_ANNOTATIONS: &[&str] = &["Nullable", "CheckForNull"];

// Como IntelliJ, un método sin anotación propia hereda la `@Nullable` o `@CheckForNull` del que
// redefine (`Jenkins.getItem(String)` redefine el `@CheckForNull` de `ItemGroup`), sea de una clase
// del proyecto o de un jar. Con varios tipos del mismo nombre simple no se sabe cuál es el de arriba.
pub(super) fn overrides_nullable(
    types: &ProjectTypes<'_>,
    library: &Library,
    declaration: &Declaration,
) -> bool {
    let declares_non_null = declaration
        .annotations
        .iter()
        .any(|annotation| NON_NULL_ANNOTATIONS.contains(&simple_name(annotation)));
    let owner = &declaration.owner.name;
    if declares_non_null || declaration.is_constructor || types.is_ambiguous(owner) {
        return false;
    }
    let in_project = project_lineage(types, library, owner)
        .iter()
        .skip(1)
        .any(|ancestor| {
            types.declarations_of(ancestor).any(|(_, inherited)| {
                inherited.return_nullness == ReturnNullness::Nullable
                    && has_same_signature(inherited, declaration)
            })
        });
    in_project
        || library_ancestors(types, library, owner).iter().any(|class| {
            let overloads = library.overloads(class, &declaration.name, declaration.parameters.len());
            !overloads.is_empty() && overloads.iter().all(is_annotated_nullable)
        })
}

// El mismo nombre y los mismos tipos escritos: un parámetro genérico que la clase de abajo concreta
// no coincide, y la anotación no se hereda.
pub(super) fn has_same_signature(inherited: &Declaration, declaration: &Declaration) -> bool {
    !inherited.is_constructor
        && inherited.name == declaration.name
        && inherited.arity == declaration.arity
        && inherited.parameters.len() == declaration.parameters.len()
        && inherited
            .parameters
            .iter()
            .zip(&declaration.parameters)
            .all(|(above, below)| above.type_name == below.type_name)
}

// Si el jar anota el retorno `@Nullable` o `@CheckForNull`.
pub(super) fn is_annotated_nullable(method: &Method) -> bool {
    method
        .return_annotations
        .iter()
        .any(|annotation| NULLABLE_ANNOTATIONS.contains(&simple_name(annotation)))
}

fn simple_name(annotation: &str) -> &str {
    annotation
        .trim_start_matches(ANNOTATION_MARK)
        .rsplit(QUALIFIER_SEPARATOR)
        .next()
        .unwrap_or(annotation)
}

// La declaración que empieza exactamente en esa línea y columna.
pub(super) fn declaration_at(summary: &JavaSummary, line: usize, column: usize) -> Option<&Declaration> {
    summary
        .declarations
        .iter()
        .find(|declaration| declaration.position.line == line && declaration.position.column == column)
}

// Si el método que está en esa posición redefine a uno del proyecto que declara no nulo lo que
// devuelve (`@NonNull`, o una marca `@NullMarked`), y el de abajo no dice nada: IntelliJ le hereda
// el contrato. Sólo con clases del proyecto.
pub(super) fn overrides_non_null_return(
    types: &ProjectTypes<'_>,
    library: &Library,
    summary: &JavaSummary,
    (line, column): (usize, usize),
) -> bool {
    let Some(declaration) = declaration_at(summary, line, column) else {
        return false;
    };
    declared_lineage(types, library, &declaration.owner.name, summary)
        .iter()
        .any(|ancestor| {
            types.declarations_of(ancestor).any(|(declaring, inherited)| {
                has_same_signature(inherited, declaration)
                    && inherited.return_nullness == ReturnNullness::Unannotated
                    && (inherited
                        .annotations
                        .iter()
                        .any(|annotation| NON_NULL_ANNOTATIONS.contains(&simple_name(annotation)))
                        || types.is_marked(declaring, inherited.owner.null_marking))
            })
        })
}

// Las clases del proyecto de las que hereda un tipo, empezando por los padres que le escribe su
// propio archivo: con varios tipos del mismo nombre simple (`DescriptorImpl`) sigue siendo el suyo.
pub(super) fn declared_lineage(
    types: &ProjectTypes<'_>,
    library: &Library,
    owner: &str,
    summary: &JavaSummary,
) -> Vec<String> {
    let mut lineage: Vec<String> = Vec::new();
    for parent in supertypes_of(types, library, owner, summary) {
        let Resolved::Project(name) = parent else {
            continue;
        };
        if types.is_ambiguous(&name) {
            continue;
        }
        for ancestor in project_lineage(types, library, &name) {
            if ancestor != owner && !lineage.contains(&ancestor) {
                lineage.push(ancestor);
            }
        }
    }
    lineage
}
