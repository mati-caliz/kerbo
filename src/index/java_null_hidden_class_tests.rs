use super::java_null_tests::findings_in;

const HIDDEN: &str = r#"package app;

class Outer {
    private static class Plugins {
        Object get(String id) {
            if (id.isEmpty()) {
                return new Object();
            }
            return null;
        }
    }

    private static class Extended {
        Object get(String id) {
            return null;
        }
    }

    private static class Child extends Extended {
    }

    void use(Plugins plugins, Extended extended) {
        plugins.get("a").hashCode();
        extended.get("b").hashCode();
    }
}
"#;

// Un método de una clase privada que nadie extiende en el archivo no se puede redefinir: su
// `return null` lo hace posiblemente nulo. Con una subclase en el archivo, sí se puede.
#[test]
fn a_private_class_without_subclasses_has_closed_methods() {
    assert_eq!(findings_in(HIDDEN, "data-flow-issue"), ["23:26 hashCode()"]);
}
