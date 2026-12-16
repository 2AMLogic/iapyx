//! Expressions: from the syntax tree to the design's trees.
//!
//! A literal becomes its value, a name becomes the object it resolves to,
//! and an operator becomes a node over its operands. A form elaboration
//! does not read becomes an unread expression, reported where it stands.

use iapyx_syntax::ast::{self, AstNode, Expr as Written};
use iapyx_syntax::SyntaxElement::{Node, Token};
use iapyx_syntax::SyntaxKind::{self, *};
use iapyx_syntax::{SyntaxNode, SyntaxToken};
use iapyx_value::{Bit, Vec4};

use super::{Ctx, Elaborator};
use crate::design::{
    BinaryOp, Callee, Code, Const, Expr, ExprId, ExprKind, Loc, Section, Select, TimeUnit, UnaryOp,
};

/// The most bits an integer literal may have.
const MAX_LITERAL_BITS: u32 = 1 << 20;

impl Elaborator {
    /// Lowers an expression node to an expression of the design.
    pub(crate) fn lower_expr(&mut self, ctx: Ctx, node: &SyntaxNode) -> ExprId {
        let loc = self.loc(node);
        match node.kind() {
            EXPR => {
                let Some(inner) = node
                    .children_with_tokens()
                    .find(|element| !element.is_trivia() && element.kind() != ATTRIBUTE)
                else {
                    return self.unread_expr(loc);
                };
                match inner {
                    Node(inner) => self.lower_expr(ctx, &inner),
                    Token(token) => match token.kind() {
                        STRING => self.string_const(&token),
                        _ => {
                            self.unsupported(Section::SvExpressions, loc, "a keyword literal");
                            self.unread_expr(loc)
                        }
                    },
                }
            }
            NUMBER => {
                let value = self.number(node);
                self.builder.add_expr(Expr {
                    kind: ExprKind::Const(value),
                    loc,
                })
            }
            PATH_EXPR => self.path(ctx, node),
            PAREN_EXPR => match node.children().next() {
                Some(inner) => self.lower_expr(ctx, &inner),
                None => {
                    self.unsupported(Section::Expressions, loc, "an empty parenthesis");
                    self.unread_expr(loc)
                }
            },
            UNARY_EXPR => {
                let unary = ast::UnaryExpr::from_syntax(node.clone());
                let (Some(text), Some(operand)) = (unary.op(), unary.operand()) else {
                    self.unsupported(Section::SvExpressions, loc, "a unary operator");
                    return self.unread_expr(loc);
                };
                let Some(op) = unary_op(text) else {
                    self.unsupported(Section::SvExpressions, loc, "a unary operator");
                    return self.unread_expr(loc);
                };
                let operand = self.lower_expr(ctx, &operand);
                self.builder.add_expr(Expr {
                    kind: ExprKind::Unary { op, operand },
                    loc,
                })
            }
            BINARY_EXPR => {
                let operands = self.operands(ctx, node, 2);
                let binary = ast::BinaryExpr::from_syntax(node.clone());
                let Some(op) = binary.op_token().and_then(|token| binary_op(token.kind())) else {
                    self.unsupported(Section::SvExpressions, loc, "a binary operator");
                    return self.unread_expr(loc);
                };
                let kind = ExprKind::Binary {
                    op,
                    lhs: operands[0],
                    rhs: operands[1],
                };
                self.builder.add_expr(Expr { kind, loc })
            }
            CONDITIONAL_EXPR => {
                let operands = self.operands(ctx, node, 3);
                let kind = ExprKind::Conditional {
                    cond: operands[0],
                    then: operands[1],
                    otherwise: operands[2],
                };
                self.builder.add_expr(Expr { kind, loc })
            }
            CONCAT => {
                let mut parts = Vec::new();
                for written in ast::all_exprs(node.clone()) {
                    parts.push(self.written(ctx, &written));
                }
                let kind = ExprKind::Concat(parts.into_boxed_slice());
                self.builder.add_expr(Expr { kind, loc })
            }
            REPLICATION => self.replication(ctx, node),
            CALL => {
                let kind = self.call(ctx, node);
                self.builder.add_expr(Expr { kind, loc })
            }
            MIN_TYP_MAX => {
                let operands = self.operands(ctx, node, 3);
                let kind = ExprKind::MinTypMax {
                    min: operands[0],
                    typ: operands[1],
                    max: operands[2],
                };
                self.builder.add_expr(Expr { kind, loc })
            }
            kind => {
                let (section, what) = unread_expression(kind);
                self.unsupported(section, loc, what);
                self.unread_expr(loc)
            }
        }
    }

    /// Lowers an expression as the typed view gives it: a node, a string
    /// literal or a keyword literal.
    pub(crate) fn written(&mut self, ctx: Ctx, written: &Written) -> ExprId {
        match written {
            Written::Node(kind) => self.lower_expr(ctx, kind.syntax()),
            Written::Str(token) => self.string_const(token),
            Written::Token(token) => {
                let loc = self.token_loc(token);
                self.unsupported(Section::SvExpressions, loc, "a keyword literal");
                self.unread_expr(loc)
            }
        }
    }

    /// An expression elaboration could not read; the caller reports it.
    pub(crate) fn unread_expr(&mut self, loc: Loc) -> ExprId {
        self.builder.add_expr(Expr {
            kind: ExprKind::Unsupported,
            loc,
        })
    }

    /// The `count` operands of a node, each lowered; a missing operand is
    /// reported.
    fn operands(&mut self, ctx: Ctx, node: &SyntaxNode, count: usize) -> Vec<ExprId> {
        let written: Vec<Written> = ast::all_exprs(node.clone()).collect();
        if written.len() != count {
            let loc = self.loc(node);
            self.unsupported(
                Section::Expressions,
                loc,
                "an expression with a missing operand",
            );
        }
        let mut operands: Vec<ExprId> =
            written.iter().map(|expr| self.written(ctx, expr)).collect();
        while operands.len() < count {
            operands.push(self.unread_expr(self.loc(node)));
        }
        operands
    }

    fn replication(&mut self, ctx: Ctx, node: &SyntaxNode) -> ExprId {
        let loc = self.loc(node);
        let replication = ast::Replication::from_syntax(node.clone());
        let (count, operand) = match (replication.count(), replication.operand()) {
            (Some(count), Some(operand)) => (self.lower_expr(ctx, &count), operand),
            _ => {
                self.unsupported(Section::Expressions, loc, "a replication");
                return self.unread_expr(loc);
            }
        };
        let mut parts = Vec::new();
        for written in ast::all_exprs(operand.syntax().clone()) {
            parts.push(self.written(ctx, &written));
        }
        self.builder.add_expr(Expr {
            kind: ExprKind::Replicate {
                count,
                parts: parts.into_boxed_slice(),
            },
            loc,
        })
    }

    // ---- names ----------------------------------------------------------

    /// A name with its selects: the object it resolves to, then a select
    /// per `[ ... ]` after it (IEEE 1364-2005 §5.2.1).
    fn path(&mut self, ctx: Ctx, node: &SyntaxNode) -> ExprId {
        let path = ast::PathExpr::from_syntax(node.clone());
        let loc = self.loc(node);
        let segments: Vec<String> = path.segments().collect();
        if path.is_system() {
            let name = segments
                .first()
                .map_or_else(String::new, |name| name.trim_start_matches('$').to_owned());
            if path.selects().next().is_some() {
                self.unsupported(Section::SystemCalls, loc, "a select of a system name");
                return self.unread_expr(loc);
            }
            return self.builder.add_expr(Expr {
                kind: ExprKind::Call {
                    callee: Callee::System(name),
                    args: Box::from([]),
                },
                loc,
            });
        }
        if segments.len() != 1 {
            self.unsupported(Section::Names, loc, "a hierarchical reference");
            return self.unread_expr(loc);
        }
        let name = segments[0].as_str();
        let Some(object) = self.lookup(ctx, name) else {
            if self.is_module_scope(ctx, name) {
                self.unsupported(Section::Names, loc, "a reference to a module scope");
            } else {
                self.error(Code::Undeclared, loc, format!("nothing declares `{name}`"));
            }
            return self.unread_expr(loc);
        };
        let mut id = self.builder.add_expr(Expr {
            kind: ExprKind::Ref(object),
            loc,
        });
        for select in path.selects() {
            let select_loc = self.loc(&select);
            let kind = match self.select(ctx, &select, id) {
                Some(select) => ExprKind::Select { base: id, select },
                None => ExprKind::Unsupported,
            };
            id = self.builder.add_expr(Expr {
                kind,
                loc: Loc {
                    end: select_loc.end,
                    ..loc
                },
            });
        }
        id
    }

    /// What one `[ ... ]` after a name selects.
    fn select(&mut self, ctx: Ctx, node: &SyntaxNode, _base: ExprId) -> Option<Select> {
        let bounds: Vec<SyntaxNode> = ast::exprs(node).collect();
        let mut operands = Vec::new();
        for bound in &bounds {
            operands.push(self.lower_expr(ctx, bound));
        }
        match operands.as_slice() {
            [index] => Some(Select::Bit(*index)),
            [first, second] => {
                let token = node
                    .children_with_tokens()
                    .find(|element| matches!(element.kind(), PLUS_COLON | DASH_COLON))
                    .map(|token| token.kind());
                Some(match token {
                    Some(PLUS_COLON) => Select::Up {
                        base: *first,
                        width: *second,
                    },
                    Some(DASH_COLON) => Select::Down {
                        base: *first,
                        width: *second,
                    },
                    _ => Select::Part {
                        left: *first,
                        right: *second,
                    },
                })
            }
            _ => {
                let loc = self.loc(node);
                self.unsupported(Section::Expressions, loc, "a select");
                None
            }
        }
    }

    // ---- calls ----------------------------------------------------------

    /// A call: a system task or function by name; a function of the
    /// design is reported until tasks and functions are elaborated.
    fn call(&mut self, ctx: Ctx, node: &SyntaxNode) -> ExprKind {
        let call = ast::Call::from_syntax(node.clone());
        let loc = self.loc(node);
        let Some(callee) = call.callee() else {
            self.unsupported(Section::Expressions, loc, "a call");
            return ExprKind::Unsupported;
        };
        let path: String = callee.segments().collect::<Vec<String>>().join(".");
        let callee = if callee.is_system() {
            Callee::System(path.trim_start_matches('$').to_owned())
        } else {
            self.unsupported(
                Section::TasksFunctions,
                loc,
                &format!("a call of a function `{path}`"),
            );
            Callee::Function(path)
        };
        let mut args = Vec::new();
        for arg in call.args().into_iter().flat_map(|list| list.args()) {
            let arg_loc = self.loc(arg.syntax());
            if arg.is_empty() {
                self.unsupported(Section::SvExpressions, arg_loc, "an empty argument");
                args.push(self.unread_expr(arg_loc));
                continue;
            }
            if arg.name().is_some() {
                self.unsupported(Section::SvExpressions, arg_loc, "a named argument");
            }
            match arg.expr() {
                Some(written) => args.push(self.written(ctx, &written)),
                None => {
                    self.unsupported(Section::SvExpressions, arg_loc, "an argument");
                    args.push(self.unread_expr(arg_loc));
                }
            }
        }
        ExprKind::Call {
            callee,
            args: args.into_boxed_slice(),
        }
    }

    // ---- literals -------------------------------------------------------

    /// A string literal, with its escape sequences decoded (IEEE 1364-2005
    /// §2.6.1; IEEE 1800 clause 5).
    fn string_const(&mut self, token: &SyntaxToken) -> ExprId {
        let loc = self.token_loc(token);
        let bytes = self.string(token);
        self.builder.add_expr(Expr {
            kind: ExprKind::Const(Const::Str(bytes)),
            loc,
        })
    }

    /// The characters of a string literal.
    fn string(&mut self, token: &SyntaxToken) -> Vec<u8> {
        let text = token.text();
        let loc = self.token_loc(token);
        let inner = text
            .strip_prefix('"')
            .and_then(|text| text.strip_suffix('"'))
            .unwrap_or(text);
        let bytes = inner.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut index = 0;
        while index < bytes.len() {
            let byte = bytes[index];
            index += 1;
            if byte != b'\\' {
                out.push(byte);
                continue;
            }
            let Some(&next) = bytes.get(index) else {
                break;
            };
            index += 1;
            match next {
                b'n' => out.push(b'\n'),
                b't' => out.push(b'\t'),
                b'\\' => out.push(b'\\'),
                b'"' => out.push(b'"'),
                b'v' => out.push(0x0b),
                b'f' => out.push(0x0c),
                b'a' => out.push(0x07),
                b'0'..=b'7' => {
                    let mut value = u16::from(next - b'0');
                    let mut digits = 1;
                    while digits < 3 {
                        let Some(digit @ b'0'..=b'7') = bytes.get(index).copied() else {
                            break;
                        };
                        value = value * 8 + u16::from(digit - b'0');
                        index += 1;
                        digits += 1;
                    }
                    if value == 0 {
                        self.error(
                            Code::Literal,
                            loc,
                            "a string holds a null character".to_owned(),
                        );
                    }
                    out.push(value as u8);
                }
                b'x' => {
                    let mut value = 0u8;
                    let mut digits = 0;
                    while digits < 2 {
                        let Some(digit) = bytes
                            .get(index)
                            .and_then(|byte| (*byte as char).to_digit(16))
                        else {
                            break;
                        };
                        value = value * 16 + digit as u8;
                        index += 1;
                        digits += 1;
                    }
                    out.push(value);
                }
                other => {
                    self.error(
                        Code::Literal,
                        // The backslash: one past the opening quote.
                        Loc {
                            start: loc.start + (index - 1) as u32,
                            ..loc
                        },
                        format!("unknown escape sequence `\\{}`", other as char),
                    );
                    out.push(other);
                }
            }
        }
        out
    }

    /// The value of a number literal (IEEE 1364-2005 §2.5). A literal
    /// that cannot be read as written is reported and reads as zero.
    pub(super) fn number(&mut self, node: &SyntaxNode) -> Const {
        let loc = self.loc(node);
        let tokens: Vec<SyntaxToken> = node
            .descendant_tokens()
            .filter(|token| !token.is_trivia())
            .collect();
        let real = tokens.iter().find(|token| token.kind() == REAL_NUMBER);
        let unit = tokens.iter().find(|token| token.kind() == TIME_UNIT);
        let unbased = tokens.iter().find(|token| token.kind() == UNBASED);
        let base = tokens.iter().find(|token| token.kind() == BASE);
        if let Some(unit) = unit {
            // A time literal, `1ns` or `2.1ms` (IEEE 1800 §5.8).
            let number = tokens
                .iter()
                .find(|token| matches!(token.kind(), INT_NUMBER | REAL_NUMBER));
            let value =
                number.and_then(|number| number.text().replace('_', "").parse::<f64>().ok());
            return match (value, time_unit(unit.text())) {
                (Some(value), Some(unit)) => Const::Time { value, unit },
                _ => {
                    self.error(
                        Code::Literal,
                        loc,
                        "a time literal that cannot be read".to_owned(),
                    );
                    Const::Time {
                        value: 0.0,
                        unit: TimeUnit::S,
                    }
                }
            };
        }
        if let Some(real) = real {
            let value: f64 = real.text().replace('_', "").parse().unwrap_or_else(|_| {
                self.error(
                    Code::Literal,
                    loc,
                    format!("`{}` is not a real number", real.text()),
                );
                0.0
            });
            return Const::Real(value);
        }
        if let Some(unbased) = unbased {
            let bit = match unbased
                .text()
                .trim_start_matches('\'')
                .to_ascii_lowercase()
                .as_str()
            {
                "1" => Bit::One,
                "x" => Bit::X,
                "z" => Bit::Z,
                _ => Bit::Zero,
            };
            return Const::Fill(bit);
        }
        let Some(base) = base else {
            return self.decimal(&tokens, loc);
        };
        let text = base.text();
        let signed = text.contains(['s', 'S']);
        let radix = text
            .chars()
            .rev()
            .find(char::is_ascii_alphabetic)
            .unwrap_or('d')
            .to_ascii_lowercase();
        let size = node.child_node(NUMBER_SIZE).and_then(|size| {
            size.first_token_text()
                .map(|size| size.replace('_', "").parse::<u32>().unwrap_or(u32::MAX))
        });
        let digits = node
            .child_node(NUMBER_VALUE)
            .and_then(|value| value.first_token_text().map(str::to_owned))
            .unwrap_or_default();
        if matches!(size, Some(0)) {
            self.error(
                Code::Literal,
                loc,
                "an integer literal has size zero".to_owned(),
            );
        }
        if matches!(size, Some(size) if size > MAX_LITERAL_BITS) {
            self.error(
                Code::Literal,
                loc,
                format!("an integer literal of more than {MAX_LITERAL_BITS} bits"),
            );
        }
        self.based(&digits, radix, size, signed, loc)
    }

    /// A simple decimal number: 32 bits, signed, truncated to them.
    fn decimal(&mut self, tokens: &[SyntaxToken], loc: Loc) -> Const {
        let digits = tokens
            .iter()
            .find(|token| token.kind() == INT_NUMBER)
            .map_or("0", |token| token.text());
        // An unsized decimal is at least 32 bits and keeps its magnitude;
        // one of 32 bits or more gains a sign bit so it stays positive (IEEE
        // 1364-2005 §2.5.1; the reference's default expression width).
        let bits = self.decimal_bits(digits, MAX_LITERAL_BITS, loc);
        let needed = bits.len() as u32;
        // The sign bit stays clear: 2^31 and up need a 33rd bit.
        let width = if needed < 32 { 32 } else { needed + 1 };
        Const::Int {
            value: Vec4::from_bits(&bits).resized(width, iapyx_value::Sign::Unsigned),
            signed: true,
        }
    }

    /// A based number: its digits, extended or truncated to its size; an
    /// unsized one is at least 32 bits (IEEE 1364-2005 §2.5.1). An
    /// unsized or sized literal whose leftmost digit is `x` or `z` is
    /// extended with that value.
    fn based(
        &mut self,
        digits: &str,
        radix: char,
        size: Option<u32>,
        signed: bool,
        loc: Loc,
    ) -> Const {
        let bits = if radix == 'd' {
            self.decimal_bits(
                digits,
                size.unwrap_or(MAX_LITERAL_BITS).min(MAX_LITERAL_BITS),
                loc,
            )
        } else {
            self.digit_bits(digits, radix, loc)
        };
        let needed = bits.len() as u32;
        let width = size.unwrap_or(needed.max(32)).min(MAX_LITERAL_BITS);
        if size.is_some_and(|size| size < needed) {
            let mut warning = crate::design::Diagnostic::error(
                Code::Literal,
                loc,
                "the literal has more digits than its size keeps".to_owned(),
            );
            warning.severity = crate::design::Severity::Warning;
            self.report(warning);
        }
        let pad = match bits.first() {
            Some(Bit::X) => Bit::X,
            Some(Bit::Z) => Bit::Z,
            _ => Bit::Zero,
        };
        let mut all = vec![pad; width.saturating_sub(needed) as usize];
        all.extend(bits);
        if all.len() > width as usize {
            all = all[all.len() - width as usize..].to_vec();
        }
        Const::Int {
            value: Vec4::from_bits(&all),
            signed,
        }
    }

    /// Multiply the accumulated magnitude by ten and add each digit, carrying
    /// in base 2^32. Keep the low words and one overflow bit for the size warning.
    fn decimal_bits(&mut self, digits: &str, width: u32, loc: Loc) -> Vec<Bit> {
        decimal_magnitude(digits, width).unwrap_or_else(|ch| {
            self.error(Code::Literal, loc, format!("`{ch}` is not a decimal digit"));
            vec![Bit::Zero]
        })
    }

    /// The bits a based number's digits give, most significant first.
    fn digit_bits(&mut self, digits: &str, radix: char, loc: Loc) -> Vec<Bit> {
        let mut bits = Vec::new();
        for character in digits.chars().filter(|character| *character != '_') {
            let unknown_digit = match character {
                'x' | 'X' => Some(Bit::X),
                'z' | 'Z' | '?' => Some(Bit::Z),
                _ => None,
            };
            let Some(digit) = character.to_digit(16) else {
                if unknown_digit.is_some() {
                    let width = match radix {
                        'b' => 1,
                        'o' => 3,
                        _ => 4,
                    };
                    bits.extend(std::iter::repeat_n(unknown_digit.unwrap_or(Bit::X), width));
                    continue;
                }
                self.error(
                    Code::Literal,
                    loc,
                    format!("`{character}` is not a digit of the literal"),
                );
                continue;
            };
            let (per_digit, limit) = match radix {
                'b' => (1, 2u32),
                'o' => (3, 8),
                _ => (4, 16),
            };
            if digit >= limit {
                self.error(
                    Code::Literal,
                    loc,
                    format!("`{character}` is not a digit of the literal's base"),
                );
                continue;
            }
            for shift in (0..per_digit).rev() {
                bits.push(if digit >> shift & 1 == 1 {
                    Bit::One
                } else {
                    Bit::Zero
                });
            }
        }
        bits
    }
}

/// Whether a node is an expression: an `EXPR`, or one of the nodes the
/// parser builds for an operator, a literal or a name.
pub(crate) fn is_expression(node: &SyntaxNode) -> bool {
    node.kind() == EXPR || ast::expr_kind(node.clone()).is_some()
}

/// The expression nodes among a node's direct children, in order.
pub(crate) fn expression_children(node: &SyntaxNode) -> Vec<SyntaxNode> {
    node.children().filter(is_expression).collect()
}

/// The simple identifier a node is, when it is one: a name with no select.
pub(crate) fn simple_name(node: &SyntaxNode) -> Option<&str> {
    (node.kind() == PATH_EXPR
        && node.child_node(SELECT).is_none()
        && node.child_nodes(PATH_NAME).count() == 1)
        .then(|| node.child_text(PATH_NAME))
        .flatten()
}

/// A unary operator's keyword.
fn unary_op(text: &str) -> Option<UnaryOp> {
    Some(match text {
        "+" => UnaryOp::Plus,
        "-" => UnaryOp::Minus,
        "!" => UnaryOp::LogicalNot,
        "~" => UnaryOp::BitNot,
        "&" => UnaryOp::ReduceAnd,
        "~&" => UnaryOp::ReduceNand,
        "|" => UnaryOp::ReduceOr,
        "~|" => UnaryOp::ReduceNor,
        "^" => UnaryOp::ReduceXor,
        "~^" | "^~" => UnaryOp::ReduceXnor,
        _ => return None,
    })
}

/// A binary operator's token.
fn binary_op(kind: SyntaxKind) -> Option<BinaryOp> {
    Some(match kind {
        PLUS => BinaryOp::Add,
        DASH => BinaryOp::Sub,
        STAR => BinaryOp::Mul,
        SLASH => BinaryOp::Div,
        PERCENT => BinaryOp::Rem,
        POW => BinaryOp::Pow,
        AND2 => BinaryOp::LogicalAnd,
        OR2 => BinaryOp::LogicalOr,
        LT => BinaryOp::Less,
        LE => BinaryOp::LessEq,
        GT => BinaryOp::Greater,
        GE => BinaryOp::GreaterEq,
        EQ2 => BinaryOp::Eq,
        NE => BinaryOp::Ne,
        EQ3 => BinaryOp::CaseEq,
        NE3 => BinaryOp::CaseNe,
        EQ_QUESTION => BinaryOp::WildcardEq,
        NE_QUESTION => BinaryOp::WildcardNe,
        AMP => BinaryOp::BitAnd,
        PIPE => BinaryOp::BitOr,
        CARET => BinaryOp::BitXor,
        TILDE_CARET | CARET_TILDE => BinaryOp::BitXnor,
        SHL => BinaryOp::ShiftLeft,
        SHR => BinaryOp::ShiftRight,
        ASHL => BinaryOp::ArithShiftLeft,
        ASHR => BinaryOp::ArithShiftRight,
        ARROW => BinaryOp::Implies,
        EQUIV => BinaryOp::Equiv,
        _ => return None,
    })
}

/// A time unit as a token writes it.
fn time_unit(text: &str) -> Option<TimeUnit> {
    Some(match text {
        "s" => TimeUnit::S,
        "ms" => TimeUnit::Ms,
        "us" => TimeUnit::Us,
        "ns" => TimeUnit::Ns,
        "ps" => TimeUnit::Ps,
        "fs" => TimeUnit::Fs,
        _ => return None,
    })
}

/// The section an unread expression belongs to, and how to name it.
fn unread_expression(kind: SyntaxKind) -> (Section, &'static str) {
    match kind {
        MACRO_ITEM => (Section::Macros, "a text macro left unexpanded"),
        INSIDE_EXPR => (Section::SvExpressions, "an `inside` expression"),
        MATCHES_EXPR => (Section::SvExpressions, "a `matches` expression"),
        ASSIGN_PATTERN => (Section::SvExpressions, "an assignment pattern"),
        STREAM_CONCAT => (Section::SvExpressions, "a streaming concatenation"),
        CAST_EXPR => (Section::SvExpressions, "a cast"),
        TYPE_EXPR => (Section::SvExpressions, "a `type` expression"),
        NEW_EXPR => (Section::SvExpressions, "a `new` expression"),
        TAGGED_EXPR => (Section::SvExpressions, "a tagged union expression"),
        POSTFIX_EXPR => (Section::SvExpressions, "an increment or a decrement"),
        DIST_EXPR => (Section::Constraints, "a `dist` expression"),
        CYCLE_DELAY | FIRST_MATCH_EXPR | SEQUENCE_EXPR | PROPERTY_EXPR | PROPERTY_IF
        | PROPERTY_CASE | COND_PREDICATE => (Section::Assertions, "a property or a sequence"),
        _ => (Section::SvExpressions, "an expression of IEEE 1800"),
    }
}

/// Accumulates decimal digits with a bounded number of words. Keeps an overflow
/// marker ahead of the low words so callers can diagnose discarded digits.
pub(super) fn decimal_magnitude(digits: &str, width: u32) -> Result<Vec<Bit>, char> {
    let max_words = width.div_ceil(32) as usize;
    let mut words: Vec<u32> = Vec::new();
    let mut overflow = false;
    for ch in digits.chars().filter(|&ch| ch != '_') {
        if let Some(bit @ (Bit::X | Bit::Z)) = Bit::from_char(ch) {
            return Ok(vec![bit]);
        }
        let Some(digit) = ch.to_digit(10) else {
            return Err(ch);
        };
        let mut carry = u64::from(digit);
        for word in &mut words {
            let product = 10 * u64::from(*word) + carry;
            *word = product as u32;
            carry = product >> 32;
        }
        if carry != 0 {
            if words.len() < max_words {
                words.push(carry as u32);
            } else {
                overflow = true;
            }
        }
    }
    let mut bits = Vec::new();
    if overflow {
        bits.push(Bit::One);
    }
    for word in words.into_iter().rev() {
        for shift in (0..32).rev() {
            let set = word >> shift & 1 != 0;
            if set || !bits.is_empty() {
                bits.push(if set { Bit::One } else { Bit::Zero });
            }
        }
    }
    if bits.is_empty() {
        bits.push(Bit::Zero);
    }
    Ok(bits)
}
