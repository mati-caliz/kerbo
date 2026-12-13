use super::java_null_tests::findings_in_files;

const DEREFERENCING: &str = r"package app.util;

public class Os {
    public static boolean isFamily(String family, String actual) {
        return actual.contains(family);
    }
}
";

const DELEGATING: &str = r"package app.impl;

public class Os {
    public static boolean isFamily(String family, String actual) {
        return app.util.Os.isFamily(family, actual);
    }
}
";

const SAME_PACKAGE: &str = r"package app.util;

import static org.junit.jupiter.api.Assertions.assertThrows;

class OsTest {
    void nulls() {
        assertThrows(NullPointerException.class, () -> Os.isFamily(null, null));
    }
}
";

const IMPORTED: &str = r"package app.impl;

import app.util.Os;

class Caller {
    void nulls() {
        Os.isFamily(null, null);
    }
}
";

const UNRESOLVED: &str = r"package other;

class Caller {
    void nulls() {
        Os.isFamily(null, null);
    }
}
";

// Con dos clases `Os` en el proyecto, el método es el de la que se importa o la del mismo paquete;
// la otra (que delega sin desreferenciar) no cuenta. Sin import ni paquete en común, se exige que
// las dos coincidan.
#[test]
fn an_ambiguous_simple_name_picks_the_imported_or_same_package_class() {
    assert_eq!(
        findings_in_files(
            &[DEREFERENCING, DELEGATING, SAME_PACKAGE, UNRESOLVED],
            "null-argument"
        ),
        ["7:74 actual"]
    );
    assert_eq!(
        findings_in_files(&[DEREFERENCING, DELEGATING, IMPORTED], "null-argument"),
        ["7:27 actual"]
    );
}
