//! Recursive descent over a small generic grammar: blocks, fields, statements, values. It knows no feature by name
//! (that is `lower`), so text using features we do not support yet still gets a tree.

use crate::syntax::{SyntaxKind, SyntaxKind::*, SyntaxNode, lex};
use oxcad_model::Diagnostic;
use rowan::{Checkpoint, GreenNodeBuilder};

pub struct Parse {
    pub root: SyntaxNode,
    pub errors: Vec<Diagnostic>,
}

/// Never fails: whatever the errors, `root` prints back to `text`.
pub fn parse(text: &str) -> Parse {
    let mut p = Parser {
        tokens: lex(text),
        pos: 0,
        offset: 0,
        depth: 0,
        height: 0,
        builder: GreenNodeBuilder::new(),
        errors: Vec::new(),
    };
    p.builder.start_node(Root.into());
    p.entries();
    while p.peek().is_some() {
        p.error("unexpected `}`");
        p.push();
        p.entries();
    }
    p.skip_trivia();
    p.builder.finish_node();
    Parse { root: SyntaxNode::new_root(p.builder.finish()), errors: p.errors }
}

/// Deeper nesting is an error rather than a stack overflow.
const MAX_DEPTH: usize = 64;
/// A long calculation is a deep tree too: `1 + 1 + 1` is `(1 + 1) + 1`, and `a.b.c` is `(a.b).c`. Counted with what the
/// parentheses contain.
const MAX_HEIGHT: usize = 256;

struct Parser<'t> {
    tokens: Vec<(SyntaxKind, &'t str)>,
    pos: usize,
    offset: usize,
    depth: usize,
    /// Levels of the tree of the last value read.
    height: usize,
    builder: GreenNodeBuilder<'static>,
    errors: Vec<Diagnostic>,
}

impl Parser<'_> {
    /// Next token that is neither a space nor a comment. Those join the tree only when the parser moves past them,
    /// so a node never ends with the space that follows it.
    fn peek(&self) -> Option<SyntaxKind> {
        self.tokens[self.pos..].iter().map(|t| t.0).find(|k| !k.is_trivia())
    }

    fn skip_trivia(&mut self) {
        while self.tokens.get(self.pos).is_some_and(|t| t.0.is_trivia()) {
            self.push_raw();
        }
    }

    /// [`Self::peek`], but only if the token is on the current line.
    fn peek_same_line(&self) -> Option<SyntaxKind> {
        let next = self.tokens[self.pos..].iter().find(|t| !t.0.is_trivia() || t.1.contains('\n'))?;
        (!next.0.is_trivia()).then_some(next.0)
    }

    fn push_raw(&mut self) {
        let (kind, text) = self.tokens[self.pos];
        self.builder.token(kind.into(), text);
        self.offset += text.len();
        self.pos += 1;
    }

    /// Consumes the next token, if any.
    fn push(&mut self) {
        self.skip_trivia();
        if self.pos < self.tokens.len() {
            self.push_raw();
        }
    }

    fn error(&mut self, message: impl Into<String>) {
        self.error_code("E0101", message);
    }

    /// Reports at the next token.
    fn error_code(&mut self, code: &'static str, message: impl Into<String>) {
        let (start, text) = self.next_token();
        self.errors.push(Diagnostic::new(code, message, start..start + text.len()));
    }

    /// Offset and text of the next token; empty at the end of the file.
    fn next_token(&self) -> (usize, &str) {
        let mut offset = self.offset;
        for (kind, text) in &self.tokens[self.pos..] {
            if !kind.is_trivia() {
                return (offset, text);
            }
            offset += text.len();
        }
        (offset, "")
    }

    fn found(&self) -> String {
        match self.next_token().1 {
            "" => "found the end of the file".into(),
            text => format!("found `{text}`"),
        }
    }

    fn expect(&mut self, kind: SyntaxKind, what: &str) {
        if self.peek() == Some(kind) {
            self.push();
        } else {
            let found = self.found();
            self.error(format!("expected {what}, {found}"));
            self.skip_line();
        }
    }

    /// After an error: resume on the next line, or at a brace.
    fn skip_line(&mut self) {
        while self.peek_same_line().is_some_and(|k| !matches!(k, LBrace | RBrace)) {
            self.push();
        }
    }

    fn checkpoint(&mut self) -> Checkpoint {
        self.skip_trivia();
        self.builder.checkpoint()
    }

    fn wrap(&mut self, start: Checkpoint, kind: SyntaxKind) {
        self.builder.start_node_at(start, kind.into());
        self.builder.finish_node();
    }

    /// Fields, assignments, statements and blocks, up to a `}` or the end.
    fn entries(&mut self) {
        loop {
            match self.peek() {
                None | Some(RBrace) => return,
                Some(Comma) => self.push(),
                Some(Ident) => self.entry(),
                Some(_) => {
                    let found = self.found();
                    self.error(format!("expected a field, a statement or a block, {found}"));
                    self.push();
                    self.skip_line();
                }
            }
        }
    }

    fn entry(&mut self) {
        let start = self.checkpoint();
        self.push();
        match self.peek_same_line() {
            Some(kind @ (Colon | Equals)) => {
                self.push();
                self.value();
                self.wrap(start, if kind == Colon { Field } else { Assign });
                return;
            }
            Some(Ident | Str | Number | LParen | LBrace) => {}
            _ => {
                self.error("expected `:`, `=`, a name or `{` after this word");
                self.wrap(start, Statement);
                return self.skip_line();
            }
        }
        loop {
            match self.peek_same_line() {
                Some(Ident) => self.push(),
                Some(Str | Number | LParen) => self.primary(),
                Some(LBrace) => {
                    self.push();
                    self.nested(Self::entries);
                    self.expect(RBrace, "`}`");
                    return self.wrap(start, Block);
                }
                Some(Equals) => {
                    self.push();
                    self.value();
                    return self.wrap(start, Assign);
                }
                _ => return self.wrap(start, Statement),
            }
        }
    }

    /// Runs a rule one level deeper, or skips the rest of the file when it is nested too deep.
    fn nested(&mut self, rule: fn(&mut Self)) {
        if self.depth == MAX_DEPTH {
            self.error("nested too deep");
            while self.peek().is_some() {
                self.push();
            }
            return;
        }
        self.depth += 1;
        rule(self);
        self.depth -= 1;
    }

    fn value(&mut self) {
        self.nested(Self::sum);
    }

    fn sum(&mut self) {
        self.binary(&[Plus, Minus], |p| p.binary(&[Star, Slash], |p| p.nested(Self::unary)));
    }

    fn binary(&mut self, operators: &[SyntaxKind], operand: fn(&mut Self)) {
        let start = self.checkpoint();
        operand(self);
        while self.peek().is_some_and(|k| operators.contains(&k)) {
            let left = self.height;
            if self.too_high(left) {
                return;
            }
            self.push();
            operand(self);
            self.height = left.max(self.height) + 1;
            self.wrap(start, Binary);
        }
    }

    /// Skips the rest of the file when a value of this height cannot grow any more.
    fn too_high(&mut self, height: usize) -> bool {
        if height < MAX_HEIGHT {
            return false;
        }
        self.error("calculation too long");
        while self.peek().is_some() {
            self.push();
        }
        true
    }

    fn unary(&mut self) {
        if self.peek() == Some(Minus) {
            let start = self.checkpoint();
            self.push();
            self.nested(Self::unary);
            self.height += 1;
            self.wrap(start, Unary);
        } else {
            self.postfix();
        }
    }

    fn postfix(&mut self) {
        let start = self.checkpoint();
        self.primary();
        loop {
            let left = self.height;
            match self.peek_same_line() {
                Some(Dot | LParen | LBracket) if self.too_high(left) => return,
                Some(Dot) => {
                    self.push();
                    self.expect(Ident, "a name after `.`");
                    self.wrap(start, Member);
                }
                Some(LParen) => {
                    self.push();
                    self.items(RParen, "`)`");
                    self.wrap(start, Call);
                }
                Some(LBracket) => {
                    self.push();
                    self.items(RBracket, "`]`");
                    self.wrap(start, Index);
                }
                _ => return,
            }
            self.height = left.max(self.height) + 1;
        }
    }

    fn primary(&mut self) {
        let start = self.checkpoint();
        self.height = 0;
        match self.peek() {
            Some(Number) => {
                self.push();
                if self.peek_same_line() == Some(Ident) {
                    self.error_code("E0103", "a unit after a number is not supported yet: write the value in mm");
                    self.push();
                }
                self.wrap(start, Literal);
            }
            Some(Str) => {
                self.push();
                self.wrap(start, Literal);
            }
            Some(Ident) => {
                let new = self.next_token().1 == "new";
                self.push();
                if new && self.peek_same_line() == Some(Str) {
                    self.push();
                    self.wrap(start, New);
                } else {
                    self.wrap(start, Name);
                }
            }
            Some(LParen) => {
                self.push();
                self.items(RParen, "`)`");
                self.height += 1;
                self.wrap(start, Tuple);
            }
            Some(LBracket) => {
                self.push();
                self.items(RBracket, "`]`");
                self.height += 1;
                self.wrap(start, List);
            }
            _ => {
                let found = self.found();
                self.error(format!("expected a value, {found}"));
                self.skip_line();
            }
        }
    }

    /// Values separated by commas, up to the closing token. `near: value` is a named argument.
    fn items(&mut self, close: SyntaxKind, close_text: &str) {
        let mut highest = 0;
        while self.peek().is_some_and(|k| k != close) {
            let start = self.checkpoint();
            let errors = self.errors.len();
            self.value();
            if self.peek() == Some(Colon) {
                self.push();
                self.value();
                self.wrap(start, Field);
            }
            highest = highest.max(self.height);
            if self.errors.len() > errors {
                return;
            }
            if self.peek() != Some(Comma) {
                break;
            }
            self.push();
        }
        self.height = highest;
        self.expect(close, close_text);
    }
}
