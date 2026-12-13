use super::tests::{expected, lints, rendered_where, strict};
use crate::rules::{JavaRule, RuleId};

// Un método que nadie puede redefinir y siempre devuelve uno de sus parámetros o `this` deja la
// variable como estaba. No cuenta si el método se puede redefinir, si reasigna el parámetro o si la
// variable va en otro lugar.
#[test]
fn assigning_what_a_closed_method_always_returns_is_reported() {
    let source = "class Queue {
    private java.util.List<String> items;

    java.util.List<String> all(java.util.List<String> found, String item) {
        found = keep(found, item);
        found = keep(items, item);
        found = open(found, item);
        found = replaced(found, item);
        Queue queue = new Queue();
        queue = queue.with(item);
        queue = queue.other(item);
        return found;
    }

    private java.util.List<String> keep(java.util.List<String> kept, String item) {
        if (item.isEmpty()) {
            return kept;
        }
        kept.add(item);
        return kept;
    }

    java.util.List<String> open(java.util.List<String> kept, String item) {
        return kept;
    }

    private java.util.List<String> replaced(java.util.List<String> kept, String item) {
        kept = new java.util.ArrayList<>();
        return kept;
    }

    private Queue with(String item) {
        items.add(item);
        return this;
    }

    private Queue other(String item) {
        return item.isEmpty() ? this : new Queue();
    }
}
";
    let found = rendered_where(&lints(source, &strict()), |rule| {
        rule == RuleId::Java(JavaRule::AlreadyAssigned)
    });
    assert_eq!(
        found,
        expected(
            "5:9 already-assigned found
10:9 already-assigned queue"
        )
    );
}

#[test]
fn a_private_field_assigned_only_once_may_be_final() {
    let source = "class A {
    private java.time.Instant createdAt = java.time.Instant.now();
    private int count = 0;
    private String name;
    private String label;
    @org.mockito.Spy
    private Object spy = new Object();
    private static int shared = 1;
    private final int done = 1;

    A(String name) {
        this.name = name;
        this.label = name;
    }

    A() {
        this(\"x\");
    }

    void bump() {
        count++;
        label = \"y\";
    }
}
";
    let found = rendered_where(&lints(source, &strict()), |rule| {
        rule == RuleId::Java(JavaRule::FieldMayBeFinal)
    });
    assert_eq!(
        found,
        expected(
            "2:31 field-may-be-final createdAt
4:20 field-may-be-final name
8:24 field-may-be-final shared"
        )
    );
}

// Sólo cuenta lo que ya tenía la variable en el mismo bloque: el valor por defecto de un arreglo de
// una dimensión, o el mismo literal recién asignado. Usarla en el medio lo olvida, y pasar el
// arreglo a otro lado deja de seguirlo.
#[test]
fn assigning_the_value_a_local_already_holds_is_reported() {
    let source = "class A {
    void f(int[] given) {
        final boolean[] flags = new boolean[2];
        flags[0] = true;
        flags[1] = false;
        final int[][] grid = new int[2][3];
        grid[1][2] = 0;
        grid[1][2] = 100;
        grid[1][2] = 100;
        int count = 0;
        count = 0;
        use(count);
        count = 0;
        final int[] shared = new int[2];
        Object alias = shared;
        shared[0] = 1;
        use(alias);
        shared[0] = 1;
        given[0] = 1;
        given[0] = 1;
        flags[3] = false;
        String[] names = new String[1];
        for (int i = 0; i < names.length; i++) {
            names[i] = \"x\";
        }
        names[0] = null;
    }

    void use(Object value) {
    }
}
";
    let found = rendered_where(&lints(source, &strict()), |rule| {
        rule == RuleId::Java(JavaRule::AlreadyAssigned)
    });
    assert_eq!(
        found,
        expected(
            "5:9 already-assigned flags[1]
9:9 already-assigned grid[1][2]
11:9 already-assigned count"
        )
    );
}

// Una rama arranca con lo que fija su condición: `if (carry)` deja `carry` en `true` (también en
// un `if` anidado), `case 2:` deja `state` en 2 si el grupo anterior no sigue de largo, y el `else`
// de `x != 0` deja `x` en 0. Un campo no cuenta: cualquier llamada lo puede cambiar.
#[test]
fn assigning_the_value_a_branch_condition_fixes_is_reported() {
    let source = "class A {
    boolean flag;

    void f(int[] parts, int state, int other) {
        boolean carry = true;
        for (int i = 0; i < parts.length; i++) {
            if (carry) {
                if (parts[i] < 3) {
                    carry = false;
                } else {
                    parts[i] = 0;
                    carry = true;
                }
            }
        }
        switch (state) {
            case 1:
                state = 1;
            case 2:
                state = 2;
                break;
            case 3:
                if (other > 0) {
                    state = 3;
                }
                break;
            default:
                state = 0;
        }
        if (other != 0) {
            other = 1;
        } else {
            other = 0;
        }
        if (!carry && state == 4) {
            carry = false;
            state = 5;
        }
        if (flag) {
            flag = true;
        }
    }
}
";
    let found = rendered_where(&lints(source, &strict()), |rule| {
        rule == RuleId::Java(JavaRule::AlreadyAssigned)
    });
    assert_eq!(
        found,
        expected(
            "12:21 already-assigned carry
18:17 already-assigned state
24:21 already-assigned state
33:13 already-assigned other
36:13 already-assigned carry"
        )
    );
}
