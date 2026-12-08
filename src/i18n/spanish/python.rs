use crate::i18n::catalog::{RuleText, family_lookup};

const UNKNOWN: RuleText = RuleText::new(
    "Regla de ruff",
    "seguí la indicación de la regla",
    "ruff la marca en su conjunto por defecto.",
    "Ver la documentación de ruff.",
);

family_lookup!(python);
