use std::cell::RefCell;
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use super::class_code::{ClassCode, parse_code};
use super::class_file::{ClassFile, parse};
use super::jdk::Jdk;
use super::method::Method;
use super::null_parameters::ParameterKey;
use super::zip::Archive;

const CLASS_EXTENSION: &str = ".class";
const PACKAGE_INFO: &str = "package-info";
const QUALIFIER_SEPARATOR: char = '.';
const PATH_SEPARATOR: char = '/';
const NESTED_SEPARATOR: char = '$';
const NULL_MARKED: &str = "NullMarked";
const NON_NULL_API: &str = "NonNullApi";
const NULL_MARKED_LABEL: &str = "@NullMarked";
const NON_NULL_API_LABEL: &str = "@NonNullApi";

// Las clases de las dependencias, leídas a pedido: el índice de cada jar al cargar, y cada clase
// la primera vez que se la busca.
pub struct Library {
    archives: Vec<Archive>,
    owners: HashMap<String, usize>,
    duplicated: HashSet<String>,
    classes: RefCell<HashMap<String, Option<Rc<ClassFile>>>>,
    jdk: Option<Jdk>,
    jdk_classes: RefCell<HashMap<String, Option<Rc<ClassFile>>>>,
    codes: RefCell<HashMap<String, Option<Rc<ClassCode>>>>,
    inferred_parameters: RefCell<HashMap<ParameterKey, Option<bool>>>,
    release: Option<u32>,
}

impl Library {
    pub fn load(jars: &[PathBuf]) -> Self {
        let mut seen_jars = HashSet::new();
        let archives: Vec<Archive> = jars
            .iter()
            .filter(|jar| seen_jars.insert(jar.file_name().map(ToOwned::to_owned)))
            .filter_map(|jar| Archive::open(jar).ok())
            .collect();
        let mut owners = HashMap::new();
        let mut duplicated = HashSet::new();
        for (index, archive) in archives.iter().enumerate() {
            for name in archive.names().filter(|name| name.ends_with(CLASS_EXTENSION)) {
                register(&mut owners, &mut duplicated, name, index);
            }
        }
        Self {
            archives,
            owners,
            duplicated,
            classes: RefCell::new(HashMap::new()),
            jdk: None,
            jdk_classes: RefCell::new(HashMap::new()),
            codes: RefCell::new(HashMap::new()),
            inferred_parameters: RefCell::new(HashMap::new()),
            release: None,
        }
    }

    // El `release` de Java del proyecto, si el build lo dice.
    pub const fn with_release(mut self, release: Option<u32>) -> Self {
        self.release = release;
        self
    }

    pub const fn release(&self) -> Option<u32> {
        self.release
    }

    // El JDK va aparte de las dependencias: `class` sigue siendo sólo lo que viene de los jars, porque
    // las reglas de nulos usan esas clases para saber qué anota una librería, y el JDK no anota nada.
    pub fn with_jdk(self, jdk: Option<Jdk>) -> Self {
        Self { jdk, ..self }
    }

    pub fn is_empty(&self) -> bool {
        self.owners.is_empty()
    }

    // Una clase por su nombre de Java: `a.b.C` y también la anidada `a.b.C.D` (`a/b/C$D.class`).
    pub fn class(&self, name: &str) -> Option<Rc<ClassFile>> {
        if let Some(known) = self.classes.borrow().get(name) {
            return known.clone();
        }
        let found = entry_candidates(name)
            .into_iter()
            .find_map(|entry| self.read_class(&entry));
        self.classes.borrow_mut().insert(name.to_owned(), found.clone());
        found
    }

    // Si más de un jar trae la clase (`jakarta.servlet.ServletException` en `jakarta.servlet-api` y en
    // `winstone`): IntelliJ la resuelve a veces con uno y a veces con otro.
    pub fn is_duplicated(&self, name: &str) -> bool {
        entry_candidates(name)
            .iter()
            .any(|entry| self.duplicated.contains(entry))
    }

    pub fn has_class(&self, name: &str) -> bool {
        entry_candidates(name).iter().any(|entry| {
            self.owners.contains_key(entry) || self.jdk.as_ref().is_some_and(|jdk| jdk.contains(entry))
        })
    }

    // Una clase de las dependencias o, si no está ahí, del JDK.
    pub fn class_or_jdk(&self, name: &str) -> Option<Rc<ClassFile>> {
        self.class(name).or_else(|| self.jdk_class(name))
    }

    fn jdk_class(&self, name: &str) -> Option<Rc<ClassFile>> {
        let jdk = self.jdk.as_ref()?;
        if let Some(known) = self.jdk_classes.borrow().get(name) {
            return known.clone();
        }
        let found = entry_candidates(name)
            .into_iter()
            .find_map(|entry| parse(&jdk.read(&entry)?).ok().map(Rc::new));
        self.jdk_classes
            .borrow_mut()
            .insert(name.to_owned(), found.clone());
        found
    }

    // El bytecode de una clase por su nombre de Java (`a.b.C.D`), de las dependencias o del JDK.
    pub fn code_of(&self, name: &str) -> Option<Rc<ClassCode>> {
        entry_candidates(name)
            .into_iter()
            .find_map(|entry| self.code_entry(&entry))
    }

    // Lo mismo por su nombre en el bytecode (`a/b/C$D`).
    pub fn code_at(&self, binary: &str) -> Option<Rc<ClassCode>> {
        self.code_entry(&format!("{binary}{CLASS_EXTENSION}"))
    }

    fn code_entry(&self, entry: &str) -> Option<Rc<ClassCode>> {
        if let Some(known) = self.codes.borrow().get(entry) {
            return known.clone();
        }
        let bytes = match self.owners.get(entry) {
            Some(owner) => self.archives.get(*owner)?.read(entry),
            None => self.jdk.as_ref()?.read_code(entry),
        };
        let found = bytes.and_then(|bytes| parse_code(&bytes).ok().map(Rc::new));
        self.codes.borrow_mut().insert(entry.to_owned(), found.clone());
        found
    }

    pub(super) const fn inferred_parameters(&self) -> &RefCell<HashMap<ParameterKey, Option<bool>>> {
        &self.inferred_parameters
    }

    fn read_class(&self, entry: &str) -> Option<Rc<ClassFile>> {
        let archive = self.archives.get(*self.owners.get(entry)?)?;
        parse(&archive.read(entry)?).ok().map(Rc::new)
    }

    // Si los parámetros y retornos de la clase son no nulos salvo que digan lo contrario, y por
    // qué: `@NullMarked` de JSpecify (Spring 7) o `@NonNullApi` de Spring (6), en la clase, en
    // las que la encierran o en el paquete.
    pub fn null_default(&self, class: &ClassFile) -> Option<&'static str> {
        let mut scopes = vec![class.name.clone()];
        let mut outer = class.name.as_str();
        while let Some((enclosing, _)) = outer.rsplit_once(QUALIFIER_SEPARATOR) {
            scopes.push(format!("{enclosing}{QUALIFIER_SEPARATOR}{PACKAGE_INFO}"));
            scopes.push(enclosing.to_owned());
            outer = enclosing;
        }
        scopes
            .iter()
            .filter_map(|scope| self.class(scope))
            .find_map(|found| label_of(&found.annotations))
    }

    // Los métodos con ese nombre y cantidad de parámetros (estáticos también) de la primera clase
    // que los declara, subiendo por la clase padre y las interfaces.
    pub fn overloads(&self, class: &str, name: &str, arity: usize) -> Vec<Method> {
        self.declared_overloads(class, name, arity)
            .map(|(_, methods)| methods)
            .unwrap_or_default()
    }

    // Lo mismo, con la clase que los declara.
    pub fn declared_overloads(
        &self,
        class: &str,
        name: &str,
        arity: usize,
    ) -> Option<(Rc<ClassFile>, Vec<Method>)> {
        self.first_up(class, Self::class_or_jdk, |found| {
            let matching: Vec<Method> = found
                .methods
                .iter()
                .filter(|method| method.name == name && method.accepts(arity) && !method.is_private())
                .cloned()
                .collect();
            (!matching.is_empty()).then(|| (Rc::clone(found), matching))
        })
    }

    // Los valores por defecto de los elementos de una anotación de las dependencias o del JDK, por
    // elemento.
    pub fn annotation_defaults(&self, name: &str) -> Vec<(String, String)> {
        self.class_or_jdk(name)
            .map(|class| {
                class
                    .methods
                    .iter()
                    .filter_map(|method| Some((method.name.clone(), method.default_value.clone()?)))
                    .collect()
            })
            .unwrap_or_default()
    }

    // La clase y todas las de arriba (padres e interfaces) que se pueden leer.
    pub fn supertypes(&self, class: &str) -> Vec<String> {
        let mut pending = vec![class.to_owned()];
        let mut seen = Vec::new();
        while let Some(current) = pending.pop() {
            if seen.contains(&current) {
                continue;
            }
            if let Some(found) = self.class_or_jdk(&current) {
                pending.extend(found.interfaces.iter().cloned());
                pending.extend(found.superclass.clone());
            }
            seen.push(current);
        }
        seen
    }

    // El método que redefine uno de esta clase: el primero con ese nombre y cantidad de
    // parámetros, subiendo por la clase padre y las interfaces.
    pub fn inherited_method(&self, class: &str, name: &str, arity: usize) -> Option<(Rc<ClassFile>, Method)> {
        self.first_up(class, Self::class, |found| {
            found
                .methods
                .iter()
                .find(|method| {
                    method.name == name
                        && method.parameter_count() == arity
                        && !method.is_private()
                        && !method.is_static()
                })
                .map(|method| (Rc::clone(found), method.clone()))
        })
    }

    // Sube desde la clase por los padres y las interfaces que `lookup` puede leer, y devuelve lo
    // primero que `pick` encuentra en alguna.
    fn first_up<T>(
        &self,
        class: &str,
        lookup: impl Fn(&Self, &str) -> Option<Rc<ClassFile>>,
        mut pick: impl FnMut(&Rc<ClassFile>) -> Option<T>,
    ) -> Option<T> {
        let mut pending = vec![class.to_owned()];
        let mut seen = HashSet::new();
        while let Some(current) = pending.pop() {
            if !seen.insert(current.clone()) {
                continue;
            }
            let Some(found) = lookup(self, &current) else {
                continue;
            };
            if let Some(picked) = pick(&found) {
                return Some(picked);
            }
            pending.extend(found.interfaces.iter().cloned());
            pending.extend(found.superclass.clone());
        }
        None
    }
}

// La primera clase de cada nombre manda; si otro jar la vuelve a traer, queda como duplicada.
fn register(owners: &mut HashMap<String, usize>, duplicated: &mut HashSet<String>, name: &str, index: usize) {
    match owners.entry(name.to_owned()) {
        Entry::Vacant(vacant) => {
            vacant.insert(index);
        }
        Entry::Occupied(_) => {
            duplicated.insert(name.to_owned());
        }
    }
}

fn label_of(annotations: &[String]) -> Option<&'static str> {
    annotations
        .iter()
        .find_map(|annotation| match annotation.rsplit(QUALIFIER_SEPARATOR).next() {
            Some(NULL_MARKED) => Some(NULL_MARKED_LABEL),
            Some(NON_NULL_API) => Some(NON_NULL_API_LABEL),
            _ => None,
        })
}

// Las entradas posibles para un nombre de Java: con cada punto final pasado a `$`, de la clase de
// nivel superior a la más anidada.
fn entry_candidates(name: &str) -> Vec<String> {
    let path = name.replace(QUALIFIER_SEPARATOR, &PATH_SEPARATOR.to_string());
    let mut candidates = vec![format!("{path}{CLASS_EXTENSION}")];
    let mut nested = path;
    while let Some(last) = nested.rfind(PATH_SEPARATOR) {
        nested.replace_range(last..=last, &NESTED_SEPARATOR.to_string());
        candidates.push(format!("{nested}{CLASS_EXTENSION}"));
    }
    candidates
}
