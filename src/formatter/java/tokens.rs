use super::input::{Tok, Token};

fn is_param_comment(tok: &Tok) -> bool {
    let Some(inner) = tok
        .text
        .strip_prefix("/*")
        .and_then(|rest| rest.strip_suffix("*/"))
    else {
        return false;
    };
    let Some(name) = inner.trim_end_matches(char::is_whitespace).strip_suffix('=') else {
        return false;
    };
    !name.is_empty()
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric() || character.is_whitespace() || "_-".contains(character)
        })
}

fn breaks_trailing_toks(token_text: &str, following: &Tok) -> bool {
    (following.is_slash_star_comment() && matches!(token_text, "(" | "<" | "."))
        || (following.is_javadoc_comment() && token_text == ";")
}

fn is_non_token(toks: &[Tok], position: usize) -> bool {
    toks.get(position).is_some_and(|tok| !tok.is_token)
}

fn skip_newlines(toks: &[Tok], position: usize) -> usize {
    let mut position = position;
    while toks.get(position).is_some_and(Tok::is_newline) {
        position = position.saturating_add(1);
    }
    position
}

// Los pedazos que no son tokens antes del próximo token: después de un comentario de parámetro se
// saltean los saltos de línea.
fn collect_before(toks: &[Tok], position: usize, before: &mut Vec<usize>) -> usize {
    let mut position = position;
    while is_non_token(toks, position) {
        before.push(position);
        let is_param = toks.get(position).is_some_and(is_param_comment);
        position = position.saturating_add(1);
        if is_param {
            position = skip_newlines(toks, position);
        }
    }
    position
}

enum AfterEnd {
    Done(usize),
    ParamComment(usize),
}

// Los pedazos que siguen al token hasta el fin de la línea, salvo un comentario que va con el
// token siguiente.
fn collect_after(toks: &[Tok], tok: usize, position: usize, after: &mut Vec<usize>) -> AfterEnd {
    let token_text = toks.get(tok).map_or("", |tok| tok.text.as_str());
    let mut position = position;
    while let Some(following) = toks.get(position).filter(|following| !following.is_token) {
        if breaks_trailing_toks(token_text, following) {
            break;
        }
        if is_param_comment(following) {
            return AfterEnd::ParamComment(position);
        }
        after.push(position);
        position = position.saturating_add(1);
        if following.text.contains(['\n', '\r']) {
            break;
        }
    }
    AfterEnd::Done(position)
}

// `JavaInput.buildTokens`: reparte los comentarios y espacios entre el token de antes y el de
// después. Un comentario de parámetro (`/* x= */`) siempre va con el token que le sigue.
pub fn build_tokens(toks: &[Tok]) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut before = Vec::new();
    let mut position = 0;
    while position < toks.len() {
        position = collect_before(toks, position, &mut before);
        if position >= toks.len() {
            break;
        }
        let tok = position;
        let mut after = Vec::new();
        let end = collect_after(toks, tok, position.saturating_add(1), &mut after);
        tokens.push(Token {
            tok,
            before: std::mem::take(&mut before),
            after,
        });
        position = match end {
            AfterEnd::Done(next) => next,
            AfterEnd::ParamComment(comment) => {
                before.push(comment);
                skip_newlines(toks, comment.saturating_add(1))
            }
        };
    }
    tokens
}
