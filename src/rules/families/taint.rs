use super::RuleId;

// Lo que llega del usuario sin limpiar a una consulta, un comando, una ruta o la respuesta HTML: las
// mismas reglas para todos los lenguajes.
rule_family!(TaintRule {
    SqlInjection => "sql-injection",
    CommandInjection => "command-injection",
    PathTraversal => "path-traversal",
    CrossSiteScripting => "xss",
});

pub const fn wrap_taint<'slots>(slots: &'slots mut [RuleId], rules: &[TaintRule]) -> &'slots mut [RuleId] {
    match (slots, rules) {
        ([slot, free @ ..], [rule, others @ ..]) => {
            *slot = RuleId::Taint(*rule);
            wrap_taint(free, others)
        }
        (free, _) => free,
    }
}
