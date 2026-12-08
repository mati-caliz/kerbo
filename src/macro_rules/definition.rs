use super::tokens::{Delimiter, Group, Leaf, LeafKind, Origin, TokenTree};

const METAVARIABLE_MARK: &str = "$";
const KIND_SEPARATOR: &str = ":";
const RULE_ARROW: &str = "=>";
const RULE_SEPARATOR: &str = ";";
const CRATE_VARIABLE: &str = "crate";
const MACRO_BANG: &str = "!";
const FUNCTION_KEYWORD: &str = "fn";
const ZERO_OR_MORE: &str = "*";
const ONE_OR_MORE: &str = "+";
const ZERO_OR_ONE: &str = "?";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FragmentKind {
    Block,
    Expr,
    Ident,
    Item,
    Lifetime,
    Literal,
    Meta,
    Pat,
    PatParam,
    Path,
    Stmt,
    Tt,
    Ty,
    Vis,
}

impl FragmentKind {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "block" => Self::Block,
            "expr" | "expr_2021" => Self::Expr,
            "ident" => Self::Ident,
            "item" => Self::Item,
            "lifetime" => Self::Lifetime,
            "literal" => Self::Literal,
            "meta" => Self::Meta,
            "pat" => Self::Pat,
            "pat_param" => Self::PatParam,
            "path" => Self::Path,
            "stmt" => Self::Stmt,
            "tt" => Self::Tt,
            "ty" => Self::Ty,
            "vis" => Self::Vis,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repeat {
    ZeroOrMore,
    OneOrMore,
    ZeroOrOne,
}

impl Repeat {
    fn from_mark(tree: &TokenTree) -> Option<Self> {
        [
            (ZERO_OR_MORE, Self::ZeroOrMore),
            (ONE_OR_MORE, Self::OneOrMore),
            (ZERO_OR_ONE, Self::ZeroOrOne),
        ]
        .into_iter()
        .find(|(mark, _)| tree.is_punct(mark))
        .map(|(_, repeat)| repeat)
    }
}

#[derive(Debug, Clone)]
pub struct Repetition<Item> {
    pub items: Vec<Item>,
    pub separator: Option<Leaf>,
    pub repeat: Repeat,
}

#[derive(Debug, Clone)]
pub enum Matcher {
    Token(Leaf),
    Group(Delimiter, Vec<Self>),
    Fragment(String, FragmentKind),
    Repetition(Repetition<Self>),
}

#[derive(Debug, Clone)]
pub enum Transcriber {
    Token(Leaf),
    Group(Delimiter, Origin, Origin, Vec<Self>),
    Variable(String),
    Crate(Origin),
    Repetition(Repetition<Self>),
}

#[derive(Debug, Clone)]
pub struct Rule {
    pub matcher: Vec<Matcher>,
    pub transcriber: Vec<Transcriber>,
}

#[derive(Debug, Clone)]
pub struct Definition {
    pub name: String,
    pub rules: Vec<Rule>,
    pub origin: Origin,
    pub mentions: Vec<String>,
    pub visible_in: Option<(usize, usize)>,
    pub shared: bool,
    pub writes_functions: bool,
}

impl Definition {
    pub fn is_visible_at(&self, at: Origin) -> bool {
        self.origin.source == at.source
            && self
                .visible_in
                .is_none_or(|(start, end)| start <= at.offset && at.offset < end)
    }
}

pub fn mentioned_macros(rules: &[Rule]) -> Vec<String> {
    let mut mentions = Vec::new();
    for rule in rules {
        collect_mentions(&rule.transcriber, &mut mentions);
    }
    mentions
}

fn collect_mentions(items: &[Transcriber], mentions: &mut Vec<String>) {
    for pair in items.windows(2) {
        if let [Transcriber::Token(name), Transcriber::Token(bang)] = pair
            && name.kind == LeafKind::Ident
            && bang.text == MACRO_BANG
            && !mentions.contains(&name.text)
        {
            mentions.push(name.text.clone());
        }
    }
    for item in items {
        match item {
            Transcriber::Group(_, _, _, inner) => collect_mentions(inner, mentions),
            Transcriber::Repetition(repetition) => collect_mentions(&repetition.items, mentions),
            Transcriber::Token(_) | Transcriber::Variable(_) | Transcriber::Crate(_) => {}
        }
    }
}

pub fn writes_functions(rules: &[Rule]) -> bool {
    rules.iter().any(|rule| has_function_keyword(&rule.transcriber))
}

fn has_function_keyword(items: &[Transcriber]) -> bool {
    items.iter().any(|item| match item {
        Transcriber::Token(leaf) => leaf.kind == LeafKind::Ident && leaf.text == FUNCTION_KEYWORD,
        Transcriber::Group(_, _, _, inner) => has_function_keyword(inner),
        Transcriber::Repetition(repetition) => has_function_keyword(&repetition.items),
        Transcriber::Variable(_) | Transcriber::Crate(_) => false,
    })
}

pub fn parse_rules(trees: &[TokenTree]) -> Option<Vec<Rule>> {
    let mut rules = Vec::new();
    let mut rest = trees;
    while let [matcher, arrow, transcriber, after @ ..] = rest {
        if !arrow.is_punct(RULE_ARROW) {
            return None;
        }
        rules.push(Rule {
            matcher: matcher_items(&matcher.group()?.trees)?,
            transcriber: transcriber_items(&transcriber.group()?.trees)?,
        });
        rest = match after {
            [separator, remaining @ ..] if separator.is_punct(RULE_SEPARATOR) => remaining,
            _ => after,
        };
    }
    rest.is_empty().then_some(rules)
}

fn matcher_items(trees: &[TokenTree]) -> Option<Vec<Matcher>> {
    items_of(trees, |first, after| {
        if let Some((group, suffix)) = repetition_start(first, after) {
            return repetition(group, suffix, matcher_items)
                .map(|(repetition, remaining)| (Matcher::Repetition(repetition), remaining));
        }
        match (first, after) {
            (
                mark,
                [
                    TokenTree::Leaf(name),
                    separator,
                    TokenTree::Leaf(kind),
                    remaining @ ..,
                ],
            ) if mark.is_punct(METAVARIABLE_MARK)
                && name.kind == LeafKind::Ident
                && separator.is_punct(KIND_SEPARATOR) =>
            {
                Some((
                    Matcher::Fragment(name.text.clone(), FragmentKind::named(&kind.text)?),
                    remaining,
                ))
            }
            (TokenTree::Group(group), _) => Some((
                Matcher::Group(group.delimiter, matcher_items(&group.trees)?),
                after,
            )),
            (TokenTree::Leaf(leaf), _) => Some((Matcher::Token(leaf.clone()), after)),
        }
    })
}

fn transcriber_items(trees: &[TokenTree]) -> Option<Vec<Transcriber>> {
    items_of(trees, |first, after| {
        if let Some((group, suffix)) = repetition_start(first, after) {
            return repetition(group, suffix, transcriber_items)
                .map(|(repetition, remaining)| (Transcriber::Repetition(repetition), remaining));
        }
        match (first, after) {
            (TokenTree::Leaf(mark), [TokenTree::Leaf(name), remaining @ ..])
                if mark.text == METAVARIABLE_MARK && name.kind == LeafKind::Ident =>
            {
                let item = if name.text == CRATE_VARIABLE {
                    Transcriber::Crate(name.origin)
                } else {
                    Transcriber::Variable(name.text.clone())
                };
                Some((item, remaining))
            }
            (TokenTree::Group(group), _) => Some((
                Transcriber::Group(
                    group.delimiter,
                    group.open,
                    group.close,
                    transcriber_items(&group.trees)?,
                ),
                after,
            )),
            (TokenTree::Leaf(leaf), _) => Some((Transcriber::Token(leaf.clone()), after)),
        }
    })
}

// Los elementos de una secuencia de árboles, leídos de a uno: `item` lee el primero (con lo que
// le sigue a la vista) y devuelve dónde sigue la secuencia. Nada si alguno no se puede leer.
fn items_of<'trees, Item>(
    trees: &'trees [TokenTree],
    item: impl Fn(&'trees TokenTree, &'trees [TokenTree]) -> Option<(Item, &'trees [TokenTree])>,
) -> Option<Vec<Item>> {
    let mut items = Vec::new();
    let mut rest = trees;
    while let Some((first, after)) = rest.split_first() {
        let (parsed, remaining) = item(first, after)?;
        items.push(parsed);
        rest = remaining;
    }
    Some(items)
}

// `$( ... )` al principio: el grupo y lo que sigue, si es el comienzo de una repetición.
fn repetition_start<'trees>(
    mark: &TokenTree,
    after: &'trees [TokenTree],
) -> Option<(&'trees Group, &'trees [TokenTree])> {
    let [TokenTree::Group(group), suffix @ ..] = after else {
        return None;
    };
    (mark.is_punct(METAVARIABLE_MARK) && group.delimiter == Delimiter::Parenthesis).then_some((group, suffix))
}

// La repetición que empieza con `group`, con su separador y su marca; nada si está mal escrita.
// `items` lee lo que va entre paréntesis.
fn repetition<'trees, Item>(
    group: &Group,
    suffix: &'trees [TokenTree],
    items: fn(&[TokenTree]) -> Option<Vec<Item>>,
) -> Option<(Repetition<Item>, &'trees [TokenTree])> {
    let (separator, repeat, remaining) = repetition_suffix(suffix)?;
    let repetition = Repetition {
        items: items(&group.trees)?,
        separator,
        repeat,
    };
    Some((repetition, remaining))
}

fn repetition_suffix(suffix: &[TokenTree]) -> Option<(Option<Leaf>, Repeat, &[TokenTree])> {
    let (first, rest) = suffix.split_first()?;
    if let Some(repeat) = Repeat::from_mark(first) {
        return Some((None, repeat, rest));
    }
    let (second, remaining) = rest.split_first()?;
    let repeat = Repeat::from_mark(second)?;
    Some((Some(first.leaf()?.clone()), repeat, remaining))
}
