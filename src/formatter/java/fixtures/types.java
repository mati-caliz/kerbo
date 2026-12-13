package com.example.types;

class Types<T extends @Nullable Object> {
  List<@Nullable String> names;
  Map<String, @Nullable List<@Nullable Integer>> nested;
  List<@A String[]> arrays;
  java.util.@A Map<K, V> qualified;
  List<? extends @Nullable T> bounded;

  void f(Object x) throws @A Exception, @B RuntimeException {
    Object o = (@A Foo) x;
    Object p = new @A Foo();
    Object q = new @B Bar<String>(1, 2);
    if (x instanceof String s && s.length() > 0) {
      return;
    }
    if (x instanceof String[] values) {
      return;
    }
    if (x instanceof List<?> list && x instanceof Map<?, ?> map) {
      return;
    }
    if (x instanceof Point(int a, var b) && x instanceof Box<String>(Point(var c, var d), String e)) {
      return;
    }
    if (somethingVeryLongToForceABreak instanceof SomeVeryLongTypeName somethingVeryLongName && other) {
      return;
    }
    try {
      run();
    } catch (IllegalStateException | IllegalArgumentException e) {
      throw e;
    } catch (final IOException | RuntimeException | SomeOtherVeryLongExceptionName | YetAnotherException e) {
      throw e;
    } catch (@SuppressWarnings("x") final Exception e) {
      throw e;
    }
  }
}

interface Mixed extends Service {
  default void g(Object o) {
    Service.super.awaitRunning(timeout);
    Object[] a = new @Nullable Object[size()];
    String[] b = new @Nullable String[] {null};
    List<? super K> c;
    List<@A ? extends B> d;
    return (DescriptorImpl) Describable.super.getDescriptor();
  }
}

class Inner extends Outer.Nested {
  Inner(Outer outer) {
    outer.super();
  }

  Inner(Outer outer, int value) {
    enclosingInstanceWithAVeryLongName.super(firstArgumentWithLongName, secondArgumentWithLongName);
  }
}
