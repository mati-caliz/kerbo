class A {
    @ParameterizedTest
    @ValueSource(strings = {"safe.property", "skip.tests", "maven.compiler.source", "project.build.outputDirectory"})
    void nonSensitiveKeys(String key) {}
  void f() { x = new String[] {"safe.property", "skip.tests", "maven.compiler.source", "project.build.out"}; }
}
