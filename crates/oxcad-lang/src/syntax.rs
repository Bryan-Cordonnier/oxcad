use SyntaxKind::*;
use rowan::TextRange;

macro_rules! syntax_kinds {
    ($($(#[$doc:meta])* $kind:ident,)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(u16)]
        pub enum SyntaxKind { $($(#[$doc])* $kind,)* }
        const ALL: &[SyntaxKind] = &[$(SyntaxKind::$kind,)*];
    };
}

syntax_kinds! {
    // Tokens
    Whitespace, Comment, Ident, Number, Str,
    LBrace, RBrace, LParen, RParen, LBracket, RBracket,
    Colon, Comma, Equals, Dot, Plus, Minus, Star, Slash,
    /// Text that is no token of the language.
    Unknown,
    // Nodes
    Root,
    /// `word word { entries }`
    Block,
    /// `word atom atom ...` on one line
    Statement,
    /// `name: value`
    Field,
    /// `name = value`, or `word name = value`
    Assign,
    /// `name`
    Name,
    /// Number or string
    Literal,
    /// `new "name"`
    New,
    Unary, Binary,
    /// `a.b`
    Member,
    /// `f(a, b)`
    Call,
    /// `a[0]`
    Index,
    /// `(a, b)`, or a parenthesised value
    Tuple,
    /// `[a, b]`
    List,
}

impl SyntaxKind {
    pub(crate) fn is_trivia(self) -> bool {
        matches!(self, Whitespace | Comment)
    }
}

impl From<SyntaxKind> for rowan::SyntaxKind {
    fn from(kind: SyntaxKind) -> Self {
        rowan::SyntaxKind(kind as u16)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Lang {}

impl rowan::Language for Lang {
    type Kind = SyntaxKind;
    fn kind_from_raw(raw: rowan::SyntaxKind) -> SyntaxKind {
        ALL[raw.0 as usize]
    }
    fn kind_to_raw(kind: SyntaxKind) -> rowan::SyntaxKind {
        kind.into()
    }
}

pub type SyntaxNode = rowan::SyntaxNode<Lang>;
pub type SyntaxToken = rowan::SyntaxToken<Lang>;

pub(crate) fn span(range: TextRange) -> oxcad_model::Span {
    range.start().into()..range.end().into()
}

/// Significant tokens directly under a node.
pub(crate) fn tokens(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> {
    node.children_with_tokens().filter_map(|e| e.into_token()).filter(|t| !t.kind().is_trivia())
}

/// Text of a node without its spaces and comments: `r . bottom` is the name `r.bottom`.
pub(crate) fn compact(node: &SyntaxNode) -> String {
    let tokens = node.descendants_with_tokens().filter_map(|e| e.into_token()).filter(|t| !t.kind().is_trivia());
    tokens.map(|t| t.text().to_string()).collect()
}

/// The tokens put end to end are the text.
pub(crate) fn lex(text: &str) -> Vec<(SyntaxKind, &str)> {
    let mut tokens = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let run = |accept: fn(char) -> bool| rest.find(|c: char| !accept(c)).unwrap_or(rest.len());
        let line = || rest.find('\n').unwrap_or(rest.len());
        let (kind, len) = match first {
            c if c.is_whitespace() => (Whitespace, run(char::is_whitespace)),
            // The invisible mark that some Windows editors put first.
            '\u{feff}' if rest.len() == text.len() => (Whitespace, first.len_utf8()),
            c if c.is_ascii_alphabetic() || c == '_' => (Ident, run(|c| c.is_ascii_alphanumeric() || c == '_')),
            c if c.is_ascii_digit() => {
                let digits = run(|c| c.is_ascii_digit());
                let decimals = rest[digits..]
                    .strip_prefix('.')
                    .map_or(0, |r| r.find(|c: char| !c.is_ascii_digit()).unwrap_or(r.len()));
                (Number, if decimals > 0 { digits + 1 + decimals } else { digits })
            }
            '/' if rest.starts_with("//") => (Comment, line()),
            '"' => match rest[1..line()].find('"') {
                Some(end) => (Str, end + 2),
                None => (Unknown, line()),
            },
            '{' => (LBrace, 1),
            '}' => (RBrace, 1),
            '(' => (LParen, 1),
            ')' => (RParen, 1),
            '[' => (LBracket, 1),
            ']' => (RBracket, 1),
            ':' => (Colon, 1),
            ',' => (Comma, 1),
            '=' => (Equals, 1),
            '.' => (Dot, 1),
            '+' => (Plus, 1),
            '-' => (Minus, 1),
            '*' => (Star, 1),
            '/' => (Slash, 1),
            c => (Unknown, c.len_utf8()),
        };
        tokens.push((kind, &rest[..len]));
        rest = &rest[len..];
    }
    tokens
}
