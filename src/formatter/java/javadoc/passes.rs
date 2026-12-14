use std::collections::VecDeque;
use std::iter::Peekable;
use std::sync::LazyLock;
use std::vec::IntoIter;

use regex::Regex;

use super::token::{Kind, Token};

type Tokens = Peekable<IntoIter<Token>>;

static LINK_END: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new("^href=[^>]*>$").ok());
static PRE_CODE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new("^[ \t]*\\{@code$").ok());

fn matches(pattern: &LazyLock<Option<Regex>>, text: &str) -> bool {
    pattern.as_ref().is_some_and(|regex| regex.is_match(text))
}

fn peek_is(tokens: &mut Tokens, kind: Kind) -> bool {
    tokens.peek().is_some_and(|token| token.is(kind))
}

fn adjacent_whitespace(tokens: &mut Tokens) -> String {
    let mut seen = String::new();
    while let Some(token) = tokens.next_if(|token| token.is(Kind::Whitespace)) {
        seen.push_str(&token.value);
    }
    seen
}

// `joinAdjacentLiteralsAndAdjacentWhitespace`: un `@` después de un espacio queda pegado al
// literal de antes, para no cortar ahí y convertirlo en una etiqueta.
pub fn join_adjacent(input: Vec<Token>) -> Vec<Token> {
    let mut output = Vec::new();
    let mut accumulated = String::new();
    let mut tokens = input.into_iter().peekable();
    while let Some(next) = tokens.peek() {
        if next.is(Kind::Literal) {
            if let Some(literal) = tokens.next() {
                accumulated.push_str(&literal.value);
            }
            continue;
        }
        if accumulated.is_empty() {
            if next.is(Kind::Whitespace) {
                let whitespace = adjacent_whitespace(&mut tokens);
                output.push(Token::new(Kind::Whitespace, &whitespace));
            } else if let Some(token) = tokens.next() {
                output.push(token);
            }
            continue;
        }
        let seen = adjacent_whitespace(&mut tokens);
        if let Some(at) = tokens.next_if(|token| token.is(Kind::Literal) && token.value.starts_with('@')) {
            accumulated.push(' ');
            accumulated.push_str(&at.value);
            continue;
        }
        output.push(Token::new(Kind::Literal, &std::mem::take(&mut accumulated)));
        if !seen.is_empty() {
            output.push(Token::new(Kind::Whitespace, &seen));
        }
    }
    if !accumulated.is_empty() {
        output.push(Token::new(Kind::Literal, &accumulated));
    }
    output
}

fn has_multiple_newlines(text: &str) -> bool {
    text.matches('\n').count() > 1
}

// `inferParagraphTags`: dos saltos de línea entre literales son un `<p>`.
pub fn infer_paragraph_tags(input: Vec<Token>) -> Vec<Token> {
    let mut output = Vec::new();
    let mut tokens = input.into_iter().peekable();
    while let Some(token) = tokens.next() {
        let is_literal = token.is(Kind::Literal);
        output.push(token);
        if !is_literal {
            continue;
        }
        if let Some(whitespace) =
            tokens.next_if(|next| next.is(Kind::Whitespace) && has_multiple_newlines(&next.value))
        {
            output.push(whitespace);
            if peek_is(&mut tokens, Kind::Literal) {
                output.push(Token::new(Kind::ParagraphOpen, "<p>"));
            }
        }
    }
    output
}

// `optionalizeSpacesAfterLinks`: el espacio después de `href=...>` puede desaparecer.
pub fn optionalize_spaces_after_links(input: Vec<Token>) -> Vec<Token> {
    let mut output = Vec::new();
    let mut tokens = input.into_iter().peekable();
    while let Some(token) = tokens.next() {
        let is_link_end = token.is(Kind::Literal) && matches(&LINK_END, &token.value);
        output.push(token);
        if is_link_end && let Some(whitespace) = tokens.next_if(|next| next.is(Kind::Whitespace)) {
            output.push(Token::new(Kind::OptionalLineBreak, &whitespace.value));
        }
    }
    output
}

// `deindentPreCodeBlocks`: dentro de `<pre>{@code` se saca la sangría común y la `}` final va
// en su línea.
pub fn deindent_pre_code_blocks(input: Vec<Token>) -> Vec<Token> {
    let mut output = Vec::new();
    let mut tokens = input.into_iter().peekable();
    while let Some(token) = tokens.next() {
        let is_pre = token.is(Kind::PreOpen);
        output.push(token);
        if !is_pre {
            continue;
        }
        let mut initial_newlines = Vec::new();
        while let Some(newline) = tokens.next_if(|next| next.is(Kind::ForcedNewline)) {
            initial_newlines.push(newline);
        }
        let starts_code = tokens
            .peek()
            .is_some_and(|next| next.is(Kind::Literal) && matches(&PRE_CODE, &next.value));
        if starts_code {
            deindent_pre_code_block(&mut output, &mut tokens);
        } else {
            output.extend(initial_newlines);
            output.extend(tokens.next());
        }
    }
    output
}

fn leading_spaces(text: &str) -> Option<usize> {
    text.find(|character| character != ' ')
}

fn deindent_pre_code_block(output: &mut Vec<Token>, tokens: &mut Tokens) {
    if let Some(open) = tokens.next() {
        output.push(Token::new(Kind::Literal, open.value.trim()));
    }
    let mut saved: VecDeque<Token> = VecDeque::new();
    while let Some(token) = tokens.next_if(|next| !next.is(Kind::PreClose)) {
        saved.push_back(token);
    }
    while saved.front().is_some_and(|token| token.is(Kind::ForcedNewline)) {
        saved.pop_front();
    }
    while saved.back().is_some_and(|token| token.is(Kind::ForcedNewline)) {
        saved.pop_back();
    }
    let Some(last) = saved.back().cloned() else {
        return;
    };
    let trailing_brace = last.is(Kind::Literal) && last.value.ends_with('}');
    if trailing_brace {
        saved.pop_back();
        if last.length() > 1 {
            let without_brace = last.value.strip_suffix('}').unwrap_or_default();
            saved.push_back(Token::new(Kind::Literal, without_brace));
            saved.push_back(Token::new(Kind::ForcedNewline, ""));
        }
    }
    let trim = saved
        .iter()
        .filter(|token| token.is(Kind::Literal))
        .filter_map(|token| leading_spaces(&token.value))
        .min();
    output.push(Token::new(Kind::ForcedNewline, "\n"));
    for token in saved {
        match trim {
            Some(trim) if trim > 0 && token.is(Kind::Literal) && token.length() > trim => {
                output.push(Token::new(
                    Kind::Literal,
                    token.value.get(trim..).unwrap_or_default(),
                ));
            }
            _ => output.push(token),
        }
    }
    output.push(if trailing_brace {
        Token::new(Kind::Literal, "}")
    } else {
        Token::new(Kind::ForcedNewline, "\n")
    });
}
