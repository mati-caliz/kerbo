use std::collections::HashMap;

const QUALIFIER_SEPARATOR: char = '.';

// El nombre completo de algo escrito con un alias del archivo: el módulo del alias y, si sigue
// algo después del primer punto, el miembro como lo arma cada lenguaje; sin alias, nada.
pub fn qualify(
    aliases: &HashMap<String, String>,
    written: &str,
    member_of: impl Fn(&str, &str) -> String,
) -> Option<String> {
    let (first, rest) = written
        .split_once(QUALIFIER_SEPARATOR)
        .map_or((written, None), |(first, rest)| (first, Some(rest)));
    let module = aliases.get(first)?;
    Some(rest.map_or_else(|| module.clone(), |rest| member_of(module, rest)))
}
