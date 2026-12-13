use super::input::JavaInput;

const NON_SEALED: &str = "non-sealed";
const NON: &str = "non";
const DASH: &str = "-";
const SEALED: &str = "sealed";

// El orden de `javax.lang.model.element.Modifier`, que es el de la JLS.
const JLS_ORDER: [&str; 14] = [
    "public",
    "protected",
    "private",
    "abstract",
    "default",
    "static",
    SEALED,
    NON_SEALED,
    "final",
    "transient",
    "volatile",
    "synchronized",
    "native",
    "strictfp",
];

// Un modificador y sus tokens: uno, o tres para `non-sealed`.
struct ModifierTokens {
    first: usize,
    last: usize,
    rank: Option<usize>,
}

fn rank_of(text: &str) -> Option<usize> {
    JLS_ORDER.iter().position(|modifier| *modifier == text)
}

fn token_text(input: &JavaInput, token: usize) -> &str {
    input.token_tok(token).text.as_str()
}

// `getModifierTokens`: consume un token, o tres si empieza con `non`.
fn next_modifier(input: &JavaInput, position: &mut usize) -> ModifierTokens {
    let first = *position;
    *position = position.saturating_add(1);
    let count = input.tokens.len();
    if token_text(input, first) != NON {
        return ModifierTokens {
            first,
            last: first,
            rank: rank_of(token_text(input, first)),
        };
    }
    let empty = ModifierTokens {
        first,
        last: first,
        rank: None,
    };
    if *position >= count {
        return empty;
    }
    let dash = *position;
    *position = position.saturating_add(1);
    if token_text(input, dash) != DASH || *position >= count {
        return empty;
    }
    let last = *position;
    *position = position.saturating_add(1);
    let rank = (token_text(input, last) == SEALED)
        .then(|| rank_of(NON_SEALED))
        .flatten();
    ModifierTokens { first, last, rank }
}

fn trivia(input: &JavaInput, toks: &[usize], text: &mut String) {
    for tok in toks {
        text.push_str(&input.tok(*tok).text);
    }
}

// Los modificadores ordenados, con los comentarios y espacios de entre medio en su lugar.
fn sorted_replacement(input: &JavaInput, run: &[ModifierTokens]) -> Option<String> {
    let ranks: Vec<usize> = run.iter().filter_map(|modifier| modifier.rank).collect();
    if ranks.is_sorted() {
        return None;
    }
    let mut sorted = ranks;
    sorted.sort_unstable();
    let mut text = String::new();
    for (position, (modifier, rank)) in run.iter().zip(&sorted).enumerate() {
        if position > 0 {
            trivia(input, input.toks_before(modifier.first), &mut text);
        }
        text.push_str(JLS_ORDER.get(*rank).copied().unwrap_or_default());
        if position.saturating_add(1) < run.len() {
            trivia(input, input.toks_after(modifier.last), &mut text);
        }
    }
    Some(text)
}

// `ModifierOrderer.reorderModifiers`: cada tira de modificadores seguidos queda en el orden de la
// JLS. Sólo mueve palabras, así que lo demás del formateo no cambia.
pub fn reorder_modifiers(source: &str) -> String {
    let Ok(input) = JavaInput::new(source) else {
        return source.to_owned();
    };
    let count = input.tokens.len();
    let mut replacements = Vec::new();
    let mut position = 0;
    while position < count {
        let start = next_modifier(&input, &mut position);
        if start.rank.is_none() {
            continue;
        }
        let mut run = vec![start];
        while position < count {
            let next = next_modifier(&input, &mut position);
            if next.rank.is_none() {
                break;
            }
            run.push(next);
        }
        let (Some(first), Some(last)) = (run.first(), run.last()) else {
            continue;
        };
        let begin = input.token_tok(first.first).position;
        let end = input.token_tok(last.last).end();
        if let Some(text) = sorted_replacement(&input, &run) {
            replacements.push((begin, end, text));
        }
    }
    let mut result = source.to_owned();
    for (begin, end, text) in replacements.into_iter().rev() {
        result.replace_range(begin..end, &text);
    }
    result
}
