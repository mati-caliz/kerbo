use super::java_null_tests::{findings_in, findings_in_files};

const UTILITIES: &str = r"package app;

import org.jspecify.annotations.Nullable;

final class Strings {
    static @Nullable String intern(@Nullable String text) {
        return text == null ? null : text.intern();
    }

    static String trimmed(String text) {
        return text.trim();
    }
}
";

const ENTRY: &str = r"package app;

class Entry {
    final String name;
    final String version;
    transient final String label;
    String mutable;

    Entry(String name, String version) {
        this.name = Strings.intern(name);
        this.version = Strings.trimmed(version);
        this.label = Strings.intern(name);
        this.mutable = Strings.intern(name);
    }
}
";

const READERS: &str = r"package app;

final class Listing {
    Entry entry;

    Listing(Entry entry) {
        this.entry = entry;
    }

    int compare(Listing other) {
        int byName = entry.name.length() - other.entry.name.length();
        return byName + entry.version.length() + entry.label.length() + entry.mutable.length();
    }

    static int measured(Entry entry) {
        return entry.name.length();
    }
}

final class Busy {
    Entry entry;

    Busy(Entry entry) {
        this.entry = entry;
        entry.hashCode();
    }

    int measured() {
        return entry.name.length();
    }
}
";

// Un campo `final` al que el constructor le da lo que devuelve un método `@Nullable` puede ser
// null al leerlo desde otra clase, como en IntelliJ: no si es `transient` o no es `final`, ni en un
// método estático, ni desde una clase cuyos constructores llaman a algo.
#[test]
fn a_final_field_initialized_from_a_nullable_call_may_be_null() {
    assert_eq!(
        findings_in_files(&[UTILITIES, ENTRY, READERS], "data-flow-issue"),
        ["11:33 length()", "11:61 length()"]
    );
}

const OWN_FIELDS: &str = r"package app;

import java.util.List;

final class Node {
    private final List<Node> children;
    private final String tag;

    Node(String tag) {
        this.tag = tag;
        this.children = null;
    }

    Node(String tag, List<Node> children) {
        this.tag = tag;
        this.children = children;
    }

    int size() {
        return tag.length() + children.size();
    }

    int checked() {
        return children != null ? children.size() : 0;
    }

    static final class Pointer {
        final Node node;

        Pointer(Node node) {
            this.node = node;
        }

        Node first() {
            return node.children.get(0);
        }
    }
}
";

// El campo propio que un constructor deja en null también, leído sin chequeo en un método de la
// clase o desde otra clase anidada.
#[test]
fn a_final_field_left_null_by_a_constructor_may_be_null() {
    assert_eq!(
        findings_in(OWN_FIELDS, "data-flow-issue"),
        ["20:40 size()", "35:34 get()"]
    );
}

const PASSED: &str = r"package app;

final class Version {
    private final int size;

    Version(String text) {
        this.size = text.length();
    }

    static final class Sorted {
        Entry entry;

        Sorted(Entry entry) {
            this.entry = entry;
        }

        boolean versions(Sorted other) {
            Version first = new Version(entry.name);
            return first.equals(new Version(other.entry.name));
        }
    }
}
";

// También llega null al parámetro que el constructor usa sin chequear, con el campo de un campo.
#[test]
fn a_final_field_initialized_from_a_nullable_call_reaches_a_non_null_parameter() {
    assert_eq!(
        findings_in_files(&[UTILITIES, ENTRY, PASSED], "null-argument"),
        ["18:41 text", "19:45 text"]
    );
}
