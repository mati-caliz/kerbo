use super::{deploy, dockerfile, eslint, go, java, python, security, shell, taint};
use crate::i18n::catalog::{RuleText, code_rule_texts};

const FILE_LENGTH: RuleText = RuleText::new(
    "The file exceeds the maximum number of lines",
    "split the file by responsibility",
    "A long file mixes responsibilities: things are hard to find and every change touches more than it should.",
    "Move each group of functions that change together to its own module, and keep the original as a facade if needed.",
);
const FUNCTION_LENGTH: RuleText = RuleText::new(
    "The function exceeds the maximum number of lines",
    "extract steps into functions with their own names",
    "A long function does several things: its name stops describing it and tests cannot target each part.",
    "Every block with a comment explaining what it does is a function waiting for its name.",
);
const CYCLOMATIC_COMPLEXITY: RuleText = RuleText::new(
    "The function has too many possible paths",
    "replace branches with early returns, lookup tables or polymorphism",
    "Every if, case, && or || is one more path: with many of them, no test covers them all.",
    "A switch that picks an action by type becomes a map from type to function.",
);
const COGNITIVE_COMPLEXITY: RuleText = RuleText::new(
    "The function is hard to read: too many nested branches",
    "flatten the nesting with early returns and helper functions",
    "Nesting costs more than the number of branches: every level is context the reader has to keep in mind.",
    "if (valid) { ...everything... } becomes if (!valid) return; ...everything...",
);
const PARAMETER_COUNT: RuleText = RuleText::new(
    "The function takes too many parameters",
    "group the parameters that travel together into an object",
    "Many positional parameters get mixed up in order and signal that the function does too much.",
    "create(name, email, age, country, plan) becomes create(data: NewUser).",
);
const SUPPRESSION_ADDED: RuleText = RuleText::new(
    "The change silences a tool instead of fixing the cause",
    "fix the cause instead of silencing the tool",
    "A new eslint-disable, noqa, nolint or @SuppressWarnings hides the problem instead of solving it.",
    "If it is a confirmed false positive, it goes as an exception in kerbo.toml with its reason, in plain sight.",
);
const TEST_DISABLED: RuleText = RuleText::new(
    "The change skips or focuses a test, leaving others unrun",
    "fix the test; do not skip it or focus it",
    "A skip stops verifying the behavior; an only leaves every other test in the file unrun.",
    "If the test is wrong, correct it; if the behavior changed, update what it verifies.",
);
const TEST_REMOVED: RuleText = RuleText::new(
    "The change deletes tests",
    "restore the tests or justify the removal",
    "Deleting a failing test makes the gate pass without fixing anything.",
    "If the code it tested is gone, say so in the commit; otherwise, the test comes back.",
);
const NESTING_DEPTH: RuleText = RuleText::new(
    "Too many nested blocks",
    "move the inner block to a function or invert the condition with an early return",
    "Every nesting level is one more condition the reader has to keep in mind to understand a line.",
    "for (...) { if (ok) { ... } } becomes for (...) { if (!ok) continue; ... }",
);
const MAGIC_NUMBER: RuleText = RuleText::new(
    "An unnamed number in the middle of the logic",
    "give it a name: a constant that says what the number is",
    "A bare 86400 forces the reader to guess what it stands for and, when it changes, to hunt down every copy.",
    "if (age >= 18) becomes const LEGAL_AGE = 18; if (age >= LEGAL_AGE).",
);
const SHORT_NAME: RuleText = RuleText::new(
    "A name too short or ambiguous for its scope",
    "use a name that says what the variable holds",
    "With a single letter you have to read the whole block to know what it is, and l, O and I look like 1 and 0.",
    "for (const o of orders) becomes for (const order of orders).",
);
const DUPLICATE_CODE: RuleText = RuleText::new(
    "A block of code copied and pasted somewhere else",
    "extract the repeated code into a shared function or type and call it from both places",
    "A copied block gets fixed in one place and stays broken in the other: every copy is a change you have to remember to repeat.",
    "Two services that validate an order the same way switch to the same validateOrder(order).",
);
const COMMENTED_CODE: RuleText = RuleText::new(
    "Code commented out instead of deleted",
    "delete the commented-out code; if you need it back, it is in the git history",
    "Commented-out code is neither compiled nor tested: it rots silently and the reader cannot tell whether it still holds.",
    "# total = sum(orders) gets deleted; if it was an alternative, it goes in the commit message.",
);
const TYPE_ESCAPE: RuleText = RuleText::new(
    "The change escapes the type system",
    "type the value; with external data, unknown plus validation",
    "any and as unknown as turn the compiler off right where it is needed most.",
    "const data: any = await res.json() becomes const data = schema.parse(await res.json()).",
);

const UNUSED_IMPORT: RuleText = RuleText::new(
    "An import that is not used",
    "delete the import",
    "An unused import suggests the file depends on something it does not use, and it adds noise to every diff of the header.",
    "import java.util.List; with no List anywhere in the file is deleted.",
);
const REDUNDANT_IMPORT: RuleText = RuleText::new(
    "A redundant import: duplicated, from java.lang or from the same package",
    "delete the duplicated import, the one from java.lang or the one from the same package",
    "Classes in java.lang and in the same package are visible without an import, and repeating an import adds nothing.",
    "import java.lang.String; is deleted: String is already in sight.",
);
const STAR_IMPORT: RuleText = RuleText::new(
    "A wildcard import that brings in the whole package",
    "import each class by name",
    "A wildcard import hides where each name comes from, and a new class in the package can clash with one you already use.",
    "import java.util.*; becomes import java.util.List; import java.util.Map;",
);
const REDUNDANT_MODIFIER: RuleText = RuleText::new(
    "A modifier that is already implied",
    "delete the modifier",
    "Repeating what the language already assumes (public in an interface, final on a private method) is noise and makes the reader wonder if it means more.",
    "In an interface, public abstract void save(); becomes void save();",
);
const FINAL_PARAMETER: RuleText = RuleText::new(
    "A parameter that is not final",
    "mark the parameter as final",
    "Reassigning a parameter overwrites the value the function was called with and confuses whoever reads the rest of the body.",
    "void charge(Order order) becomes void charge(final Order order).",
);
const FINAL_CLASS: RuleText = RuleText::new(
    "A class nobody can extend that is not final",
    "declare the class final",
    "If its constructors are private nobody outside can extend it: final says so in the signature and lets the compiler enforce it.",
    "class Dates { private Dates() {} } becomes final class Dates { private Dates() {} }.",
);

code_rule_texts!();
