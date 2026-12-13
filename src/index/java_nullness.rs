use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::java::{Declaration, Dereferenced, Field, JavaSummary, lint_at};
use super::java_project::IndexedSummary;
use crate::jvm::class_file::ClassFile;
use crate::jvm::library::Library;
use crate::jvm::method::Method;
use crate::lint::LintFinding;
use crate::lint::java_calls::ReturnType;
use crate::lint::java_owner::{NullMarking, Owner, OwnerKind};
use crate::rules::JavaRule;

const WILDCARD_SUFFIX: &str = ".*";
const JAVA_LANG: &str = "java.lang.";
const QUALIFIER_SEPARATOR: char = '.';
const NULLABLE: &str = "Nullable";
const NULLNESS_ANNOTATIONS: &[&str] = &["Nullable", "NonNull", "NotNull", "Nonnull", "CheckForNull"];
const PROJECT_DEFAULTS: &[&str] = &["NullMarked", "NonNullApi"];

// Los tipos del proyecto por nombre simple, con el archivo que los declara (para resolver sus
// padres con los imports de ese archivo).
pub struct ProjectTypes<'summary> {
    declared: HashMap<&'summary str, Vec<(&'summary JavaSummary, &'summary [String])>>,
    null_marked_packages: HashSet<&'summary str>,
}

impl<'summary> ProjectTypes<'summary> {
    pub fn new(files: &[IndexedSummary<'summary>]) -> Self {
        let mut declared: HashMap<&str, Vec<(&JavaSummary, &[String])>> = HashMap::new();
        for file in files {
            for (name, supertypes) in &file.summary.hierarchy {
                declared
                    .entry(name.as_str())
                    .or_default()
                    .push((file.summary, supertypes.as_slice()));
            }
        }
        let null_marked_packages = files
            .iter()
            .filter(|file| {
                file.summary
                    .package_annotations
                    .iter()
                    .any(|annotation| PROJECT_DEFAULTS.contains(&annotation.as_str()))
            })
            .map(|file| file.summary.package.as_str())
            .collect();
        Self {
            declared,
            null_marked_packages,
        }
    }

    // Si lo que declara un tipo del proyecto sin anotar es no nulo: por `@NullMarked` en él, en uno
    // que lo encierra o en su paquete.
    pub fn is_null_marked(&self, summary: &JavaSummary, owner: &Owner) -> bool {
        self.is_marked(summary, owner.null_marking)
    }

    // Si el código del archivo con esa marca da por no nulo lo que no se anota.
    pub fn is_marked(&self, summary: &JavaSummary, marking: NullMarking) -> bool {
        match marking {
            NullMarking::Marked => true,
            NullMarking::Unmarked => false,
            NullMarking::Unspecified => self.null_marked_packages.contains(summary.package.as_str()),
        }
    }

    pub fn is_declared(&self, name: &str) -> bool {
        self.declared.contains_key(name)
    }

    // El tipo del proyecto escrito con su paquete (`com.example.Strings`), por su nombre simple.
    pub fn qualified(&self, path: &str) -> Option<String> {
        let (package, name) = path.rsplit_once(QUALIFIER_SEPARATOR)?;
        self.declared
            .get(name)?
            .iter()
            .any(|(summary, _)| summary.package == package)
            .then(|| name.to_owned())
    }

    // Los métodos que declara un tipo del proyecto, con el archivo donde están.
    pub fn declarations_of<'query>(
        &'query self,
        owner: &'query str,
    ) -> impl Iterator<Item = (&'summary JavaSummary, &'summary Declaration)> + 'query {
        self.declared
            .get(owner)
            .into_iter()
            .flatten()
            .flat_map(move |(summary, _)| {
                summary
                    .declarations
                    .iter()
                    .filter(move |declaration| declaration.owner.name == owner)
                    .map(move |declaration| (*summary, declaration))
            })
    }

    // Los padres de un tipo del proyecto como están escritos, con el archivo que los escribe.
    pub fn written_parents<'query>(
        &'query self,
        owner: &'query str,
    ) -> impl Iterator<Item = (&'summary JavaSummary, &'summary str)> + 'query {
        self.declared
            .get(owner)
            .into_iter()
            .flatten()
            .flat_map(|(summary, parents)| parents.iter().map(|parent| (*summary, parent.as_str())))
    }

    // Cada archivo que declara un tipo con ese nombre, con los padres que le escribe ahí.
    pub fn declared_in<'query>(
        &'query self,
        owner: &'query str,
    ) -> impl Iterator<Item = (&'summary JavaSummary, &'summary [String])> + 'query {
        self.declared.get(owner).into_iter().flatten().copied()
    }

    // Si el nombre simple lo declaran varios tipos con padres distintos (cuatro `CycleDetectedException`
    // en maven, unas chequeadas y otra no): sin indexar por nombre calificado, hay que mirar cada una.
    pub fn is_ambiguous(&self, owner: &str) -> bool {
        self.declared.get(owner).is_some_and(|declarations| {
            declarations
                .iter()
                .any(|(_, parents)| declarations.first().is_some_and(|(_, first)| first != parents))
        })
    }

    // El archivo que declara un tipo visto desde otro: si hay varios tipos con ese nombre simple, el
    // que importa con su nombre calificado o, si no lo importa, el único del mismo paquete.
    pub fn declaring_file(&self, owner: &str, from: &JavaSummary) -> Option<&'summary JavaSummary> {
        let files = self.declared.get(owner)?;
        if let [(only, _)] = files.as_slice() {
            return Some(*only);
        }
        let imported_package = from.imports.iter().find_map(|path| {
            let (package, name) = path.rsplit_once(QUALIFIER_SEPARATOR)?;
            (name == owner).then_some(package)
        });
        if let Some(package) = imported_package {
            return files
                .iter()
                .map(|(summary, _)| *summary)
                .find(|summary| summary.package == package);
        }
        let mut same_package = files
            .iter()
            .map(|(summary, _)| *summary)
            .filter(|summary| summary.package == from.package);
        let found = same_package.next();
        same_package.next().is_none().then_some(found).flatten()
    }

    // Un campo de un tipo del proyecto, con el archivo donde está.
    pub fn field_of(&self, owner: &str, name: &str) -> Option<(&'summary JavaSummary, &'summary Field)> {
        self.declared.get(owner)?.iter().find_map(|(summary, _)| {
            summary
                .fields
                .iter()
                .find(|field| field.owner.name == owner && field.name == name)
                .map(|field| (*summary, field))
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Resolved {
    Project(String),
    Library(String),
}

// Calca NullableProblems para los parámetros: un método con `@Override` que redefine uno de una
// librería marcada como no nula por defecto (`@NullMarked`, `@NonNullApi`), con un parámetro sin
// anotación que en la librería no es `@Nullable`. Si el paquete del proyecto ya es no nulo por
// defecto, no hace falta anotar.
pub fn unannotated_overrides(
    types: &ProjectTypes<'_>,
    library: &Library,
    summary: &JavaSummary,
    declaration: &Declaration,
) -> Vec<LintFinding> {
    let project_default = summary
        .package_annotations
        .iter()
        .chain(&declaration.owner.annotations)
        .any(|annotation| PROJECT_DEFAULTS.contains(&annotation.as_str()));
    if !declaration.overrides || declaration.is_constructor || project_default || library.is_empty() {
        return Vec::new();
    }
    let Some((class, method)) = overridden(types, library, summary, declaration) else {
        return Vec::new();
    };
    let Some(label) = library.null_default(&class) else {
        return Vec::new();
    };
    let mut found: Vec<LintFinding> = unannotated_return(declaration, &method, label)
        .into_iter()
        .collect();
    found.extend(unannotated_parameters(declaration, &method, label));
    found
}

// Un método que devuelve un objeto, redefiniendo uno cuyo retorno no es `@Nullable`, sin decir
// nada de su nulabilidad. IntelliJ no infiere nada para el retorno: marca aunque devuelva un
// literal o un `new`.
fn unannotated_return(declaration: &Declaration, method: &Method, label: &str) -> Option<LintFinding> {
    let declares = declaration
        .annotations
        .iter()
        .any(|annotation| NULLNESS_ANNOTATIONS.contains(&annotation.as_str()));
    let inherited_nullable = method
        .return_annotations
        .iter()
        .any(|annotation| is_nullable(annotation));
    (declaration.return_type == ReturnType::Reference
        && method.returns_reference()
        && !declares
        && !inherited_nullable)
        .then(|| {
            lint_at(
                JavaRule::NullableProblems,
                &declaration.position,
                format!("{}() {label}", declaration.name),
            )
        })
}

fn unannotated_parameters(declaration: &Declaration, method: &Method, label: &str) -> Vec<LintFinding> {
    declaration
        .parameters
        .iter()
        .zip(&method.parameter_annotations)
        .filter(|(parameter, inherited)| {
            !parameter.nullness.is_annotated()
                && parameter.dereferenced == Dereferenced::No
                && !inherited.iter().any(|annotation| is_nullable(annotation))
        })
        .map(|(parameter, _)| {
            lint_at(
                JavaRule::NullableProblems,
                &parameter.position,
                format!("{} {label}", parameter.name),
            )
        })
        .collect()
}

fn is_nullable(annotation: &str) -> bool {
    annotation.rsplit(QUALIFIER_SEPARATOR).next() == Some(NULLABLE)
}

type Overridden = (Rc<ClassFile>, Method);

// El método de librería que redefine: subiendo por los padres de la clase (los del proyecto con
// los imports de su archivo) hasta encontrar una clase de librería que lo declare.
fn overridden(
    types: &ProjectTypes<'_>,
    library: &Library,
    summary: &JavaSummary,
    declaration: &Declaration,
) -> Option<Overridden> {
    let arity = declaration.parameters.len();
    let mut pending: Vec<Resolved> = if declaration.owner.kind == OwnerKind::Local {
        vec![resolve(types, library, summary, &declaration.owner.name)]
    } else {
        supertypes_of(types, library, &declaration.owner.name, summary)
    };
    let mut seen = HashSet::new();
    while let Some(next) = pending.pop() {
        match next {
            Resolved::Library(name) => {
                if let Some(found) = library.inherited_method(&name, &declaration.name, arity) {
                    return Some(found);
                }
            }
            Resolved::Project(name) => {
                if seen.insert(name.clone()) {
                    pending.extend(parents_of(types, library, &name));
                }
            }
        }
    }
    None
}

// Las clases de librería de las que hereda un tipo del proyecto, de la más cercana a la más lejana.
pub fn library_ancestors(types: &ProjectTypes<'_>, library: &Library, name: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![name.to_owned()];
    let mut seen = HashSet::new();
    while let Some(current) = pending.pop() {
        if !seen.insert(current.clone()) {
            continue;
        }
        for parent in parents_of(types, library, &current) {
            match parent {
                Resolved::Library(class) => found.push(class),
                Resolved::Project(project) => pending.push(project),
            }
        }
    }
    found
}

pub fn parents_of(types: &ProjectTypes<'_>, library: &Library, name: &str) -> Vec<Resolved> {
    types
        .declared
        .get(name)
        .into_iter()
        .flatten()
        .flat_map(|(owner, parents)| {
            parents
                .iter()
                .map(|parent| resolve(types, library, owner, parent))
        })
        .collect()
}

pub(super) fn supertypes_of(
    types: &ProjectTypes<'_>,
    library: &Library,
    owner: &str,
    summary: &JavaSummary,
) -> Vec<Resolved> {
    summary
        .hierarchy
        .iter()
        .filter(|(name, _)| name == owner)
        .flat_map(|(_, parents)| parents)
        .map(|parent| resolve(types, library, summary, parent))
        .collect()
}

// Un nombre simple de padre, con los imports del archivo: el importado (de la librería si la
// tiene, si no del proyecto), uno del proyecto, uno de un import con comodín, del mismo paquete o
// anidado en una clase importada (`JenkinsRule.WebClient` llega como `WebClient`) que esté en la
// librería, o uno de `java.lang`.
pub fn resolve(types: &ProjectTypes<'_>, library: &Library, summary: &JavaSummary, simple: &str) -> Resolved {
    if simple.contains(QUALIFIER_SEPARATOR) {
        return types
            .qualified(simple)
            .map_or_else(|| Resolved::Library(simple.to_owned()), Resolved::Project);
    }
    let in_project = types.declared.contains_key(simple);
    if let Some(imported) = summary
        .imports
        .iter()
        .find(|path| path.rsplit(QUALIFIER_SEPARATOR).next() == Some(simple))
    {
        return if in_project && !library.has_class(imported) {
            Resolved::Project(simple.to_owned())
        } else {
            Resolved::Library(imported.clone())
        };
    }
    if in_project {
        return Resolved::Project(simple.to_owned());
    }
    let nested_in_imported = summary
        .imports
        .iter()
        .filter(|path| !path.ends_with(WILDCARD_SUFFIX))
        .map(String::as_str);
    summary
        .imports
        .iter()
        .filter_map(|path| path.strip_suffix(WILDCARD_SUFFIX))
        .chain(std::iter::once(summary.package.as_str()))
        .chain(nested_in_imported)
        .map(|package| format!("{package}{QUALIFIER_SEPARATOR}{simple}"))
        .find(|candidate| library.has_class(candidate))
        .map_or_else(
            || Resolved::Library(format!("{JAVA_LANG}{simple}")),
            Resolved::Library,
        )
}

// La clase y las del proyecto de las que hereda, de la más cercana a la más lejana.
pub fn project_lineage(types: &ProjectTypes<'_>, library: &Library, owner: &str) -> Vec<String> {
    let mut lineage = vec![owner.to_owned()];
    let mut index = 0;
    while let Some(current) = lineage.get(index).cloned() {
        for parent in parents_of(types, library, &current) {
            if let Resolved::Project(name) = parent
                && !lineage.contains(&name)
            {
                lineage.push(name);
            }
        }
        index += 1;
    }
    lineage
}
