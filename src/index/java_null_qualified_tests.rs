use super::java_null_tests::findings_in;

const QUALIFIED: &str = r"package app;

import java.io.File;
import org.jspecify.annotations.Nullable;

final class Qualified {
    @Nullable String path() {
        return null;
    }

    @Nullable String other() {
        return null;
    }

    @Nullable String third() {
        return null;
    }

    void read() {
        new java.io.File(other());
        java.nio.file.Paths.get(third());
        new File(this.path());
    }
}
";

// La clase escrita con su paquete (`new java.io.File(..)`, `java.nio.file.Paths.get(..)`) se busca
// por ese nombre, y `this.path()` es la misma llamada que `path()`.
#[test]
fn a_qualified_class_and_a_this_receiver_are_resolved() {
    let mut found = findings_in(QUALIFIED, "null-argument");
    found.sort();
    assert_eq!(found, ["20:26 pathname", "21:33 first", "22:18 pathname"]);
}
