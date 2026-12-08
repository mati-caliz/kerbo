use crate::i18n::catalog::{RuleText, family_lookup};

const UNKNOWN: RuleText = RuleText::new(
    "A ruff rule",
    "follow the rule",
    "ruff reports it in its default set.",
    "See the ruff documentation.",
);

family_lookup!(python);
