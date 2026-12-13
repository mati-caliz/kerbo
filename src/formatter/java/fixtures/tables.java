package com.example.tables;

class Tables {
  void pairs() {
    Map<String, Object> map = ImmutableMap.of(
        "long", 1L,
        "float", 2.5f,
        "double", 3.5,
        "char", 'c');
    Map<String, Object> other = ImmutableMap.of(
        "boolean", true,
        "null", null,
        "field", Tables.FIELD,
        "new", new Object());
    Map<String, Object> more = ImmutableMap.of(
        "cast", (Object) value,
        "ternary", flag ? first : second,
        "lambda", (Function<String, String>) x -> x,
        "reference", (Function<String, String>) String::trim);
    Map<String, Object> rest = ImmutableMap.of(
        "access", values[0],
        "unary", -1,
        "binary", 1 + 2,
        "call", compute(1));
    Map<String, Object> hex = ImmutableMap.of(
        "hex", 0x1F,
        "class", String.class,
        "paren", (1 + 2),
        "this", this);
  }

  void rows() {
    int[] table = new int[] {
      1, 2, 3,
      4, 5, 6,
      7, 8, 9
    };
    Object[][] nested = {
      {"a", 1}, {"b", 2},
      {"c", 3}, {"d", 4}
    };
    call(
        "a", 1, 'x',
        "b", 2, 'y',
        "c", 3, 'z');
    call(
        "a", 1,
        "b", 2,
        "c", 3, 4);
    call(
        "a", 1,
          "b", 2);
    call(
        1, 2,
        "a", "b");
    call(new int[] {1, 2},
        new int[] {3, 4});
    String.format("%s y %s", first, second);
    String.format("valor {0} y otro " + "pegado", first);
    String.format("sin especificadores " + "pegado", first);
    String.format(prefix + "%s", first);
    shortItems(aaaaaaa, bbbbbbb, ccccccc, ddddddd, eeeeeee, fffffff, ggggggg, hhhhhhh, iiiiiii, jjjjjjj);
    longItems(aaaaaaaaaaaaaa, bbbbbbbbbbbbbbb, ccccccccccccccccc, dddddddddddddddd, eeeeeeeeeeeeeeeeeeeeee);
    commented(/* antes */ first, second /* después */, third);
  }
}
