package demo;

import java.util.List;
import java.util.Map;

public class Members<T extends Comparable<T>> extends Base implements Runnable, Comparable<Members<T>> {
  private static final int LIMIT = 10, OTHER = 20;
  private final Map<String, List<Integer>> values = new HashMap<>();
  @Deprecated private int[] numbers = {1, 2, 3};
  String names[];

  public Members(int a, String... rest) throws IllegalStateException {
    super(a);
    this.limit = a + LIMIT * 2;
  }

  @Override
  public void run() {
    int total = 0;
    for (int i = 0; i < LIMIT; i++) {
      total += i;
    }
    for (String name : names) {
      if (name == null) continue;
      else if (name.isEmpty()) { break; } else {
        System.out.println(name);
      }
    }
    while (total > 0) total--;
    do { total++; } while (total < 5);
    try {
      riskyOperation(total, "texto", 'c', 3.5f);
    } catch (IllegalStateException e) {
      throw new RuntimeException(e);
    } finally {
      cleanup();
    }
    synchronized (this) {
      values.put("key", List.of(1, 2, 3));
    }
    label:
    for (;;) {
      break label;
    }
    assert total > 0 : "positivo";
    Runnable r = () -> System.out.println("hola");
    java.util.function.Function<String, Integer> f = String::length;
    boolean b = total instanceof Integer && !(total == 3) || -total < 0;
    int x = b ? 1 : 2;
    Object o = (Object) values;
    int[][] grid = new int[3][4];
    return;
  }

  private static <K, V> Map<K, V> veryLongMethodNameThatNeedsToWrap(Map<K, V> firstArgument, Map<K, V> secondArgument) {
    return firstArgument.entrySet().stream().filter(entry -> entry.getKey() != null).collect(java.util.stream.Collectors.toMap(Map.Entry::getKey, Map.Entry::getValue));
  }

  abstract void nothing();

  static {
    LIMIT2 = 3;
  }

  {
    instance = 1;
  }
}
