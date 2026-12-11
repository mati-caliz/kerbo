use super::java_null_tests::findings_in;

const SUPER_REFERENCE: &str = r"package app;

import java.lang.ref.ReferenceQueue;
import java.lang.ref.WeakReference;
import java.util.List;
import org.jspecify.annotations.NullMarked;
import org.jspecify.annotations.Nullable;

@NullMarked
abstract class Finalizable<T> extends WeakReference<T> {
    Finalizable(@Nullable T referent, ReferenceQueue<? super T> queue) {
        super(referent, queue);
    }

    WeakReference<T> created(@Nullable T referent, ReferenceQueue<? super T> queue) {
        return new WeakReference<T>(referent, queue);
    }

    void listed(@Nullable T referent, List<T> list) {
        list.add(referent);
        list.add(null);
    }
}
";

// Un argumento `@Nullable` a un parámetro de un constructor del JDK cuyo tipo es una variable de la
// clase, también por `super(...)`: el flujo recorre los constructores.
#[test]
fn a_nullable_argument_to_the_library_super_constructor_is_reported() {
    assert_eq!(
        findings_in(SUPER_REFERENCE, "null-argument"),
        ["12:15 T", "16:37 T", "20:18 E", "21:18 E"]
    );
}

const INTERNED: &str = r#"package app;

import org.jspecify.annotations.Nullable;

final class Strings {
    static @Nullable String intern(@Nullable String text) {
        return text == null ? text : text.intern();
    }
}

final class Dependency {
    Dependency(String spec, String other) {
        String version = Strings.intern(spec.substring(1));
        version.split(";");
        String raw = Strings.intern(other);
        raw.trim();
    }
}
"#;

// Un método `@Nullable` con contrato `null -> null` no devuelve null si recibe otra llamada no nula.
#[test]
fn a_null_forwarding_method_with_a_present_argument_is_present() {
    assert_eq!(findings_in(INTERNED, "data-flow-issue"), ["16:13 trim()"]);
}
