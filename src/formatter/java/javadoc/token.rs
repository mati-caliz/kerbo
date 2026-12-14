use crate::formatter::java::newlines::utf16_len;

// Un javadoc clásico (`/** ... */`) o uno de Markdown (líneas `///`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flavor {
    Classic,
    Markdown,
}

// Los tokens de `javadoc/Token.java` que usa un javadoc clásico (`/** ... */`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    BeginJavadoc,
    EndJavadoc,
    FooterTagStart,
    SnippetBegin,
    SnippetEnd,
    ListOpen,
    ListClose,
    ListItemOpen,
    ListItemClose,
    HeaderOpen,
    HeaderClose,
    ParagraphOpen,
    ParagraphClose,
    BlockQuoteOpen,
    BlockQuoteClose,
    PreOpen,
    PreClose,
    CodeOpen,
    CodeClose,
    TableOpen,
    TableClose,
    MoeBeginStripComment,
    MoeEndStripComment,
    HtmlComment,
    Br,
    Whitespace,
    ForcedNewline,
    OptionalLineBreak,
    Literal,
}

impl Kind {
    // `StartOfLineToken`: después de uno de estos se sigue al principio de la línea.
    pub const fn starts_line(self) -> bool {
        matches!(
            self,
            Self::ListItemOpen | Self::HeaderOpen | Self::ParagraphOpen | Self::BlockQuoteOpen
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: Kind,
    pub value: String,
}

impl Token {
    pub fn new(kind: Kind, value: &str) -> Self {
        Self {
            kind,
            value: value.to_owned(),
        }
    }

    pub fn length(&self) -> usize {
        utf16_len(&self.value)
    }

    pub fn is(&self, kind: Kind) -> bool {
        self.kind == kind
    }
}
