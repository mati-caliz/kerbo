use std::sync::LazyLock;

use regex::Regex;

use super::token::{Flavor, Kind, Token};

// Dónde está el lexer: `{@code ...}`, `<pre>`, etc. El orden de la pila importa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Context {
    HtmlPre,
    HtmlCode,
    Table,
    Snippet,
    Brace,
    InlineTag,
}

const TAG_CONTEXTS: [Context; 2] = [Context::Snippet, Context::InlineTag];
const BRACE_CONTEXTS: [Context; 3] = [Context::Snippet, Context::InlineTag, Context::Brace];
const PRESERVE_FORMATTING_CONTEXTS: [Context; 4] = [
    Context::HtmlPre,
    Context::Table,
    Context::HtmlCode,
    Context::Snippet,
];

type Pattern = Option<Regex>;

fn pattern(source: &str) -> Pattern {
    Regex::new(&format!("^(?:{source})")).ok()
}

fn open_tag(names: &str) -> Pattern {
    pattern(&format!("(?i)<(?:{names})\\b[^>]*>"))
}

fn close_tag(names: &str) -> Pattern {
    pattern(&format!("(?i)</(?:{names})\\b[^>]*>"))
}

struct Patterns {
    newline: Pattern,
    footer_tag: Pattern,
    moe_begin: Pattern,
    moe_end: Pattern,
    html_comment: Pattern,
    pre_open: Pattern,
    pre_close: Pattern,
    code_open: Pattern,
    code_close: Pattern,
    table_open: Pattern,
    table_close: Pattern,
    list_open: Pattern,
    list_close: Pattern,
    list_item_open: Pattern,
    list_item_close: Pattern,
    header_open: Pattern,
    header_close: Pattern,
    paragraph_open: Pattern,
    paragraph_close: Pattern,
    blockquote_open: Pattern,
    blockquote_close: Pattern,
    br: Pattern,
    snippet_open: Pattern,
    inline_tag_open: Pattern,
    literal: Pattern,
    markdown_literal: Pattern,
}

static PATTERNS: LazyLock<Patterns> = LazyLock::new(|| Patterns {
    newline: pattern("[ \t]*\n"),
    footer_tag: pattern("@(?:param[ \t\n\u{000B}\u{000C}\r]+<[0-9A-Za-z_]+>|[a-z][0-9A-Za-z_]*)"),
    moe_begin: pattern(
        "<!--[ \t\n\u{000B}\u{000C}\r]*MOE:begin_intracomment_strip[ \t\n\u{000B}\u{000C}\r]*-->",
    ),
    moe_end: pattern("<!--[ \t\n\u{000B}\u{000C}\r]*MOE:end_intracomment_strip[ \t\n\u{000B}\u{000C}\r]*-->"),
    html_comment: pattern("(?s)<!--.*?-->"),
    pre_open: open_tag("pre"),
    pre_close: close_tag("pre"),
    code_open: open_tag("code"),
    code_close: close_tag("code"),
    table_open: open_tag("table"),
    table_close: close_tag("table"),
    list_open: open_tag("ul|ol|dl"),
    list_close: close_tag("ul|ol|dl"),
    list_item_open: open_tag("li|dt|dd"),
    list_item_close: close_tag("li|dt|dd"),
    header_open: open_tag("h[1-6]"),
    header_close: close_tag("h[1-6]"),
    paragraph_open: open_tag("p"),
    paragraph_close: close_tag("p"),
    blockquote_open: open_tag("blockquote"),
    blockquote_close: close_tag("blockquote"),
    br: open_tag("br"),
    snippet_open: pattern("\\{@snippet\\b"),
    inline_tag_open: pattern("\\{@[0-9A-Za-z_]*"),
    literal: pattern("(?s).[^ \t\n@<{}*]*"),
    markdown_literal: pattern("(?s).\\p{Alphabetic}*"),
});

// El javadoc tiene etiquetas sin cerrar (o de más): gjf lo deja como está.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LexError;

struct Lexer<'input> {
    input: &'input str,
    position: usize,
    token_end: usize,
    contexts: Vec<Context>,
    something_since_newline: bool,
    flavor: Flavor,
}

impl Lexer<'_> {
    fn rest(&self) -> &str {
        self.input.get(self.position..).unwrap_or_default()
    }

    fn try_consume(&mut self, expected: &str) -> bool {
        let found = self.rest().starts_with(expected);
        if found {
            self.token_end = self.position.saturating_add(expected.len());
        }
        found
    }

    fn try_regex(&mut self, regex: &Pattern) -> bool {
        let Some(found) = regex.as_ref().and_then(|regex| regex.find(self.rest())) else {
            return false;
        };
        self.token_end = self.position.saturating_add(found.end());
        true
    }

    fn read(&mut self) -> String {
        let value = self
            .input
            .get(self.position..self.token_end)
            .unwrap_or_default()
            .to_owned();
        self.position = self.token_end;
        value
    }

    fn contains_any(&self, contexts: &[Context]) -> bool {
        self.contexts.iter().any(|context| contexts.contains(context))
    }

    fn preserve_formatting(&self) -> bool {
        self.contains_any(&PRESERVE_FORMATTING_CONTEXTS)
    }

    fn pop_until(&mut self, context: Context) {
        if let Some(index) = self.contexts.iter().rposition(|each| *each == context) {
            self.contexts.truncate(index);
        }
    }

    fn pop_if_in(&mut self, contexts: &[Context]) -> Option<Context> {
        let top = self
            .contexts
            .last()
            .copied()
            .filter(|top| contexts.contains(top))?;
        self.contexts.pop();
        Some(top)
    }

    const fn check_matching_tags(&self) -> Result<(), LexError> {
        if self.contexts.is_empty() {
            Ok(())
        } else {
            Err(LexError)
        }
    }

    const fn preserved(preserve: bool, kind: Kind) -> Kind {
        if preserve { Kind::Literal } else { kind }
    }

    fn braces(&mut self) -> Option<Kind> {
        if self.try_regex(&PATTERNS.snippet_open) {
            if self.contains_any(&BRACE_CONTEXTS) {
                self.contexts.push(Context::Brace);
                return Some(Kind::Literal);
            }
            self.contexts.push(Context::Snippet);
            return Some(Kind::SnippetBegin);
        }
        if self.try_regex(&PATTERNS.inline_tag_open) {
            self.contexts.push(Context::InlineTag);
            return Some(Kind::Literal);
        }
        if self.try_consume("{") {
            if self.contains_any(&BRACE_CONTEXTS) {
                self.contexts.push(Context::Brace);
            }
            return Some(Kind::Literal);
        }
        if self.try_consume("}") {
            let popped = self.pop_if_in(&BRACE_CONTEXTS);
            return Some(if popped == Some(Context::Snippet) {
                Kind::SnippetEnd
            } else {
                Kind::Literal
            });
        }
        None
    }

    // `<pre>`, `<code>` y `<table>`: adentro se conserva el formato.
    fn preserving_tags(&mut self, preserve: bool) -> Option<Kind> {
        let tags = [
            (
                &PATTERNS.pre_open,
                &PATTERNS.pre_close,
                Context::HtmlPre,
                Kind::PreOpen,
                Kind::PreClose,
            ),
            (
                &PATTERNS.code_open,
                &PATTERNS.code_close,
                Context::HtmlCode,
                Kind::CodeOpen,
                Kind::CodeClose,
            ),
            (
                &PATTERNS.table_open,
                &PATTERNS.table_close,
                Context::Table,
                Kind::TableOpen,
                Kind::TableClose,
            ),
        ];
        for (open, close, context, open_kind, close_kind) in tags {
            if self.try_regex(open) {
                self.contexts.push(context);
                return Some(Self::preserved(preserve, open_kind));
            }
            if self.try_regex(close) {
                self.pop_until(context);
                let preserve_now = self.preserve_formatting();
                return Some(Self::preserved(preserve_now, close_kind));
            }
        }
        None
    }

    fn html(&mut self) -> Kind {
        let tags = [
            (&PATTERNS.paragraph_open, Kind::ParagraphOpen),
            (&PATTERNS.paragraph_close, Kind::ParagraphClose),
            (&PATTERNS.list_open, Kind::ListOpen),
            (&PATTERNS.list_close, Kind::ListClose),
            (&PATTERNS.list_item_open, Kind::ListItemOpen),
            (&PATTERNS.list_item_close, Kind::ListItemClose),
            (&PATTERNS.blockquote_open, Kind::BlockQuoteOpen),
            (&PATTERNS.blockquote_close, Kind::BlockQuoteClose),
            (&PATTERNS.header_open, Kind::HeaderOpen),
            (&PATTERNS.header_close, Kind::HeaderClose),
            (&PATTERNS.br, Kind::Br),
            (&PATTERNS.moe_begin, Kind::MoeBeginStripComment),
            (&PATTERNS.moe_end, Kind::MoeEndStripComment),
            (&PATTERNS.html_comment, Kind::HtmlComment),
        ];
        for (regex, kind) in tags {
            if self.try_regex(regex) {
                return kind;
            }
        }
        self.literal()
    }

    fn literal(&mut self) -> Kind {
        let pattern = match self.flavor {
            Flavor::Classic => &PATTERNS.literal,
            Flavor::Markdown => &PATTERNS.markdown_literal,
        };
        if !self.try_regex(pattern) {
            self.token_end = self.input.len();
        }
        Kind::Literal
    }

    // `consumeToken` para un javadoc clásico.
    fn consume(&mut self) -> Result<Kind, LexError> {
        let preserve = self.preserve_formatting();
        if self.try_regex(&PATTERNS.newline) {
            self.something_since_newline = false;
            return Ok(if preserve {
                Kind::ForcedNewline
            } else {
                Kind::Whitespace
            });
        }
        if self.try_consume(" ") || self.try_consume("\t") {
            return Ok(if preserve { Kind::Literal } else { Kind::Whitespace });
        }
        if !self.something_since_newline && self.try_regex(&PATTERNS.footer_tag) {
            self.check_matching_tags()?;
            self.something_since_newline = true;
            return Ok(Kind::FooterTagStart);
        }
        self.something_since_newline = true;
        if let Some(kind) = self.braces() {
            return Ok(kind);
        }
        if self.contains_any(&TAG_CONTEXTS) {
            return Ok(self.literal());
        }
        if let Some(kind) = self.preserving_tags(preserve) {
            return Ok(kind);
        }
        if preserve {
            return Ok(self.literal());
        }
        Ok(self.html())
    }
}

// `JavadocLexer.lex`: los tokens del texto de un javadoc. En uno de Markdown, `paragraphs` dice
// dónde empieza cada párrafo (lo que en gjf sale de `MarkdownPositions`).
pub fn lex(input: &str, flavor: Flavor, paragraphs: &[usize]) -> Result<Vec<Token>, LexError> {
    let mut lexer = Lexer {
        input,
        position: 0,
        token_end: 0,
        contexts: Vec::new(),
        something_since_newline: false,
        flavor,
    };
    let (begin, end) = match flavor {
        Flavor::Classic => ("/**", "*/"),
        Flavor::Markdown => ("///", ""),
    };
    let mut tokens = vec![Token::new(Kind::BeginJavadoc, begin)];
    while lexer.position < input.len() {
        if paragraphs.contains(&lexer.position) {
            tokens.push(Token::new(Kind::ParagraphOpen, ""));
        }
        let kind = lexer.consume()?;
        let value = lexer.read();
        tokens.push(Token { kind, value });
    }
    lexer.check_matching_tags()?;
    tokens.push(Token::new(Kind::EndJavadoc, end));
    Ok(tokens)
}
