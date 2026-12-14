mod lexer;
mod passes;
mod token;
mod writer;

use std::sync::LazyLock;

use regex::Regex;

use crate::formatter::java::newlines::utf16_len;
use token::{Flavor, Kind, Token};
use writer::Writer;

const JAVADOC_START: &str = "/**";
const JAVADOC_END: &str = "*/";
const ONE_LINE_FRAME: usize = "/**  */".len();
const HIDE_TAG: &str = "@hide";

static SIMPLE_TAG: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new("(?i)^<[0-9A-Za-z_]+[ \t\n\u{000B}\u{000C}\r]*/?[ \t\n\u{000B}\u{000C}\r]*>$").ok()
});
static ONE_CONTENT_LINE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new("^ */[*][*]\n *[*] (.*)\n *[*]/$").ok());
static CLASSIC_PREFIX: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new("^[ \t]*[*][ \t]?").ok());

// `standardize`: `<P>` o `<br/>` se escriben `<p>` y `<br>`.
fn standardized(token: &Token, standard: &str) -> Token {
    let is_simple = SIMPLE_TAG
        .as_ref()
        .is_some_and(|regex| regex.is_match(&token.value));
    if is_simple {
        Token::new(token.kind, standard)
    } else {
        token.clone()
    }
}

fn write_tag(writer: &mut Writer, token: &Token) {
    match token.kind {
        Kind::FooterTagStart => writer.write_footer_tag_start(token),
        Kind::SnippetBegin => writer.write_snippet_begin(token),
        Kind::SnippetEnd => writer.write_snippet_end(token),
        Kind::ListOpen => writer.write_list_open(token),
        Kind::ListClose => writer.write_list_close(token),
        Kind::ListItemOpen => writer.write_list_item_open(token),
        Kind::HeaderOpen | Kind::PreOpen | Kind::TableOpen => writer.write_blank_line_before(token),
        Kind::HeaderClose | Kind::PreClose | Kind::TableClose => writer.write_blank_line_after(token),
        Kind::ParagraphOpen => writer.write_paragraph_open(&standardized(token, "<p>")),
        Kind::BlockQuoteOpen => writer.write_block_quote_open(token),
        Kind::BlockQuoteClose => writer.write_block_quote_close(token),
        Kind::MoeBeginStripComment => writer.request_moe_begin(token),
        Kind::MoeEndStripComment => writer.write_moe_end(token),
        Kind::HtmlComment => writer.write_html_comment(token),
        Kind::Br => writer.write_br(&standardized(token, "<br>")),
        Kind::Whitespace => writer.request_whitespace(token),
        Kind::ForcedNewline => writer.write_line_break_no_auto_indent(),
        Kind::CodeOpen | Kind::CodeClose | Kind::Literal => writer.write_token(token),
        Kind::BeginJavadoc => writer.write_begin(),
        Kind::EndJavadoc | Kind::ListItemClose | Kind::OptionalLineBreak | Kind::ParagraphClose => {}
    }
}

fn render(tokens: &[Token], flavor: Flavor, block_indent: usize, max_line_length: usize) -> String {
    let mut writer = Writer::new(flavor, block_indent, max_line_length);
    for token in tokens {
        if token.is(Kind::EndJavadoc) {
            writer.write_end();
            break;
        }
        write_tag(&mut writer, token);
    }
    writer.finish()
}

const fn is_space_or_tab(character: char) -> bool {
    character == ' ' || character == '\t'
}

fn strip_common_leading_whitespace(lines: &[String]) -> String {
    let leading = lines
        .iter()
        .filter_map(|line| line.find(|character| !is_space_or_tab(character)))
        .min()
        .unwrap_or_default();
    lines
        .iter()
        .map(|line| line.get(leading..).unwrap_or_default())
        .collect::<Vec<_>>()
        .join("\n")
}

// `classicCommentText`: sin `/**` ni `*/`, sin los `*` del principio de cada línea y sin la
// sangría común.
fn classic_comment_text(input: &str) -> String {
    let stripped = input
        .strip_prefix(JAVADOC_START)
        .and_then(|rest| rest.strip_suffix(JAVADOC_END))
        .unwrap_or_default();
    let mut lines = stripped.lines();
    let mut processed: Vec<String> = lines.next().map(str::to_owned).into_iter().collect();
    for line in lines {
        let without_prefix = CLASSIC_PREFIX
            .as_ref()
            .and_then(|regex| regex.find(line))
            .map(|found| line.get(found.end()..).unwrap_or_default().to_owned());
        processed.push(without_prefix.unwrap_or_else(|| line.trim_start().to_owned()));
    }
    strip_common_leading_whitespace(&processed)
}

// `makeSingleLineIfPossible`: `/** Texto. */` si entra en una línea y no es sólo una etiqueta.
fn single_line_if_possible(block_indent: usize, formatted: String, max_line_length: usize) -> String {
    let Some(line) = ONE_CONTENT_LINE
        .as_ref()
        .and_then(|regex| regex.captures(&formatted))
        .and_then(|captures| captures.get(1))
        .map(|found| found.as_str().to_owned())
    else {
        return formatted;
    };
    if line.is_empty() {
        return "/** */".to_owned();
    }
    let room = max_line_length
        .saturating_sub(ONE_LINE_FRAME)
        .saturating_sub(block_indent);
    let fits = utf16_len(&line) <= room;
    if fits && (!line.starts_with('@') || line == HIDE_TAG) {
        format!("/** {line} */")
    } else {
        formatted
    }
}

// `JavadocFormatter.formatJavadoc` para un javadoc clásico: reparte el texto en líneas de hasta
// `max_line_length` columnas, con un `<p>` donde había una línea en blanco y los bloques
// `<pre>`, `<table>` y `{@code}` como estaban.
pub fn format_javadoc(input: &str, block_indent: usize, max_line_length: usize) -> String {
    let text = normalize_line_endings(&classic_comment_text(input));
    let Ok(tokens) = lexer::lex(&text, Flavor::Classic, &[]) else {
        return input.to_owned();
    };
    let tokens = passes::infer_paragraph_tags(passes::join_adjacent(tokens));
    let tokens = passes::deindent_pre_code_blocks(passes::optionalize_spaces_after_links(tokens));
    let formatted = render(&tokens, Flavor::Classic, block_indent, max_line_length);
    single_line_if_possible(block_indent, formatted, max_line_length)
}

fn normalize_line_endings(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

// `markdownCommentText`: el texto de cada línea después de `///`, sin la sangría común.
fn markdown_comment_text(input: &str) -> String {
    let lines: Vec<String> = input
        .lines()
        .map(|line| {
            line.find(MARKDOWN_START)
                .and_then(|index| line.get(index.saturating_add(MARKDOWN_START.len())..))
                .unwrap_or_default()
                .to_owned()
        })
        .collect();
    strip_common_leading_whitespace(&lines)
}

const MARKDOWN_START: &str = "///";
const MARKDOWN_SPECIAL: [char; 3] = ['`', '\\', '|'];
const MARKDOWN_BLOCK_STARTS: [&str; 7] = ["#", ">", "<", "[", "```", "~~~", "    "];
const LIST_MARKERS: [&str; 3] = ["-", "+", "*"];
const BREAK_CHARACTERS: [char; 4] = ['=', '-', '*', '_'];

fn starts_list_item(line: &str) -> bool {
    let trimmed = line.trim_start_matches(' ');
    let after_marker = LIST_MARKERS
        .iter()
        .find_map(|marker| trimmed.strip_prefix(marker))
        .or_else(|| {
            let digits = trimmed.trim_start_matches(|character: char| character.is_ascii_digit());
            (digits.len() < trimmed.len())
                .then(|| digits.strip_prefix(['.', ')']))
                .flatten()
        });
    after_marker.is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t']))
}

fn is_break_line(line: &str) -> bool {
    let trimmed = line.trim();
    !trimmed.is_empty()
        && trimmed
            .chars()
            .all(|character| BREAK_CHARACTERS.contains(&character) || character == ' ')
}

// Sin `MarkdownPositions` (el parser de CommonMark de gjf) sólo se formatea un javadoc de
// Markdown que es texto en párrafos: sin listas, código, citas, tablas, títulos ni HTML de bloque.
fn is_plain_markdown(text: &str) -> bool {
    !text.contains(MARKDOWN_SPECIAL)
        && text.lines().all(|line| {
            let content = line.trim_start_matches(' ');
            !MARKDOWN_BLOCK_STARTS
                .iter()
                .any(|start| content.starts_with(start) || line.starts_with(start))
                && !starts_list_item(line)
                && !is_break_line(line)
        })
}

// Dónde empieza cada párrafo: la primera línea con texto después de una en blanco.
fn paragraph_starts(text: &str) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut offset = 0_usize;
    let mut previous_blank = true;
    for line in text.split('\n') {
        let blank = line.trim_matches([' ', '\t']).is_empty();
        if previous_blank && !blank {
            let indentation = line
                .len()
                .saturating_sub(line.trim_start_matches([' ', '\t']).len());
            starts.push(offset.saturating_add(indentation));
        }
        previous_blank = blank;
        offset = offset.saturating_add(line.len()).saturating_add(1);
    }
    starts
}

// `formatJavadoc` de un javadoc de Markdown (`///`) que es sólo texto: lo demás queda como está.
pub fn format_markdown_javadoc(input: &str, block_indent: usize, max_line_length: usize) -> String {
    let text = normalize_line_endings(&markdown_comment_text(input));
    if !is_plain_markdown(&text) {
        return input.to_owned();
    }
    let Ok(tokens) = lexer::lex(&text, Flavor::Markdown, &paragraph_starts(&text)) else {
        return input.to_owned();
    };
    let tokens = passes::join_adjacent(tokens);
    let tokens = passes::deindent_pre_code_blocks(passes::optionalize_spaces_after_links(tokens));
    render(&tokens, Flavor::Markdown, block_indent, max_line_length)
}
