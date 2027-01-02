//! A user-defined primitive (IEEE 1364-2005 clause 8; IEEE 1800 clause 29):
//! its ports, its `initial` statement and the rows of its table, read into
//! the design with the rules of the clause checked.

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::{SyntaxNode, SyntaxToken};
use iapyx_value::{Bit, Vec4};

use super::{plan, Def, DefKind, Elaborator};
use crate::design::{
    Code, Const, Direction, Loc, Port, Udp, UdpEdge, UdpEntry, UdpLevel, UdpNext, UdpSymbol,
};
use crate::typing::scope::identifier_key;
use crate::udp::{accepts, fires};

/// How a port declaration declares a name.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Declared {
    Output { reg: bool },
    Input,
    Reg,
}

/// A port declaration of a primitive's header: `output [reg] name` or
/// `input name` in the list of the header, or `output [reg] name ;`,
/// `input name {, name} ;` or `reg name ;` after a list of port names.
#[derive(Clone)]
struct Declaration {
    name: String,
    declared: Declared,
    loc: Loc,
}

/// The ports of a primitive, in order.
struct Ports {
    output: String,
    reg: bool,
    inputs: Vec<String>,
}

/// What a token of a table writes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Written {
    Level(UdpLevel),
    Edge(UdpEdge),
    Dash,
}

/// The symbol one token of a table writes; `None` for any other token.
fn written(token: &SyntaxToken) -> Option<Written> {
    Some(match (token.kind(), token.text()) {
        (INT_NUMBER, "0") => Written::Level(UdpLevel::Zero),
        (INT_NUMBER, "1") => Written::Level(UdpLevel::One),
        (QUESTION, _) => Written::Level(UdpLevel::Any),
        (IDENT, "x" | "X") => Written::Level(UdpLevel::Unknown),
        (IDENT, "b" | "B") => Written::Level(UdpLevel::Bit),
        (IDENT, "r" | "R") => Written::Edge(UdpEdge::Rising),
        (IDENT, "f" | "F") => Written::Edge(UdpEdge::Falling),
        (IDENT, "p" | "P") => Written::Edge(UdpEdge::Positive),
        (IDENT, "n" | "N") => Written::Edge(UdpEdge::Negative),
        (STAR, _) => Written::Edge(UdpEdge::Any),
        (DASH, _) => Written::Dash,
        _ => return None,
    })
}

/// The level symbols a run of them written as one token gives: a digit of
/// a number is a level, `0` or `1`, and a character of an identifier is
/// one, `x`, `X`, `b` or `B`, so `(01)`, `(x1)` and `(B1)` give two.
fn levels(token: &SyntaxToken) -> Option<Vec<UdpLevel>> {
    let level = |character: char| match character {
        '0' => Some(UdpLevel::Zero),
        '1' => Some(UdpLevel::One),
        'x' | 'X' => Some(UdpLevel::Unknown),
        'b' | 'B' => Some(UdpLevel::Bit),
        _ => None,
    };
    match token.kind() {
        INT_NUMBER | IDENT => token.text().chars().map(level).collect(),
        QUESTION => Some(vec![UdpLevel::Any]),
        _ => None,
    }
}

/// The three values a table tells apart; `z` reads as `x`.
const VALUES: [UdpLevel; 3] = [UdpLevel::Zero, UdpLevel::One, UdpLevel::Unknown];

/// A row as it is written, without its `;`, comments and line breaks.
fn row_text(row: &SyntaxNode) -> String {
    let mut text = String::new();
    let mut gap = false;
    for token in row.descendant_tokens() {
        if token.is_trivia() {
            gap = !text.is_empty();
        } else if token.kind() != SEMI {
            if std::mem::take(&mut gap) {
                text.push(' ');
            }
            text.push_str(token.text());
        }
    }
    text
}

/// Whether a row writes `x` for every input and gives the output another
/// value (IEEE 1800-2017 §29.3.4). `-` gives the current state, so it is
/// `x` on a row whose current state is written `x` and on no other.
fn known_from_unknown_inputs(row: &UdpEntry) -> bool {
    let unknown = UdpSymbol::Level(UdpLevel::Unknown);
    let gives_x = match row.output {
        UdpNext::Level(level) => level == UdpLevel::Unknown,
        UdpNext::Hold => row.state == Some(UdpLevel::Unknown),
    };
    !row.inputs.is_empty() && row.inputs.iter().all(|symbol| *symbol == unknown) && !gives_x
}

/// Whether two rows of one kind, both level-sensitive or both with an edge,
/// match one event from one current state and give different outputs (IEEE
/// 1800-2017 §29.3.4). A level-sensitive row and an edge-sensitive one may
/// differ: the former decides (§29.9). One input changes in an event, so
/// edges on different inputs match no event together.
fn conflict(first: &UdpEntry, second: &UdpEntry) -> bool {
    let edge_at = |row: &UdpEntry| {
        row.inputs
            .iter()
            .position(|symbol| matches!(symbol, UdpSymbol::Edge(_)))
    };
    if edge_at(first) != edge_at(second) {
        return false;
    }
    let inputs_overlap = first
        .inputs
        .iter()
        .zip(second.inputs.iter())
        .all(|pair| match pair {
            (UdpSymbol::Level(a), UdpSymbol::Level(b)) => VALUES
                .iter()
                .any(|&value| accepts(*a, value) && accepts(*b, value)),
            (UdpSymbol::Edge(a), UdpSymbol::Edge(b)) => VALUES.iter().any(|&before| {
                VALUES
                    .iter()
                    .any(|&after| fires(*a, before, after) && fires(*b, before, after))
            }),
            _ => false,
        });
    let gives = |row: &UdpEntry, state: UdpLevel| match row.output {
        UdpNext::Level(level) => level,
        UdpNext::Hold => state,
    };
    // A combinational row has no current state, and every state passes.
    inputs_overlap
        && VALUES.iter().any(|&state| {
            [first, second]
                .iter()
                .all(|row| row.state.is_none_or(|written| accepts(written, state)))
                && gives(first, state) != gives(second, state)
        })
}

/// The ports a connection of a primitive can name, before its rules are
/// checked: the order of the header, whose first port is the output (IEEE
/// 1364-2005 §8.1.2; IEEE 1800 §29.3.2).
pub(super) fn planned_ports(primitive: &ast::UdpDecl, file: usize) -> Vec<Port> {
    let listed: Vec<_> = primitive.listed_ports().collect();
    let names = if listed.is_empty() {
        primitive
            .ports()
            .flat_map(|decl| decl.child_nodes(NAME).collect::<Vec<_>>())
            .collect()
    } else {
        listed
    };
    names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let text = name.first_token_text().unwrap_or_default().to_owned();
            Port {
                object: Some(text.clone()),
                name: text,
                members: Vec::new(),
                direction: Some(if index == 0 {
                    Direction::Output
                } else {
                    Direction::Input
                }),
                default: false,
                loc: plan::loc(file, name.text_range()),
            }
        })
        .collect()
}

impl Elaborator<'_> {
    /// A user-defined primitive: a definition to instantiate, whose ports,
    /// `initial` statement and table are read into the design (IEEE
    /// 1364-2005 clause 8; IEEE 1800 clause 29). A rule of the clause a
    /// declaration breaks is an error with the code `udp`, and the design
    /// holds the ports and the rows elaboration could read.
    pub(super) fn add_primitive(&mut self, node: SyntaxNode) {
        let loc = self.loc(&node);
        let primitive = ast::UdpDecl::from_syntax(node.clone());
        let Some(name) = primitive.name().map(str::to_owned) else {
            return;
        };
        if let Some(label) = ast::end_label(&node, KW_endprimitive) {
            let written = label.text();
            if identifier_key(written) != identifier_key(&name) {
                self.udp_error(
                    self.loc(&label),
                    format!("`{written}` does not name the primitive `{name}` it closes (A.5.1)"),
                );
            }
        }
        let def = self.builder.add_def(Def {
            name: name.clone(),
            kind: DefKind::Udp,
            loc: Some(loc),
            ports: Vec::new(),
            params: Vec::new(),
        });
        self.defs.insert(name.clone(), def);
        self.modules.push(None);
        let Some(ports) = self.primitive_ports(&node, &primitive, &name) else {
            return;
        };
        let initial = primitive
            .initial()
            .and_then(|initial| self.primitive_initial(&initial, &ports, &name));
        let entries = self.primitive_entries(&primitive, &ports, &name);
        self.builder.add_udp(Udp {
            def,
            output: ports.output,
            sequential: ports.reg,
            inputs: ports.inputs.into_boxed_slice(),
            initial,
            entries,
            loc,
        });
    }

    /// The ports of a primitive: the output is the first, and alone in
    /// being one, and every port a list of names in the header names is
    /// declared once, as `output` or as `input`. `None` when a rule is
    /// broken in a way that leaves a port unknown.
    fn primitive_ports(
        &mut self,
        node: &SyntaxNode,
        primitive: &ast::UdpDecl,
        name: &str,
    ) -> Option<Ports> {
        let mut declarations: Vec<Declaration> = Vec::new();
        for decl in primitive.ports() {
            let keyword = decl
                .first_token()
                .map_or(String::new(), |token| token.text().to_owned());
            let reg = decl
                .children_with_tokens()
                .any(|element| element.kind() == KW_reg);
            for written in decl.child_nodes(NAME) {
                let loc = self.loc(&written);
                let text = written.first_token_text().unwrap_or_default();
                let declared = match keyword.as_str() {
                    "output" => Declared::Output { reg },
                    "input" => {
                        if reg {
                            self.udp_error(
                                loc,
                                format!(
                                    "`{text}` is declared `input reg`: alone the output of a \
                                     primitive is declared `reg`"
                                ),
                            );
                        }
                        Declared::Input
                    }
                    "reg" => Declared::Reg,
                    _ => continue,
                };
                if declared != Declared::Reg
                    && declarations.iter().any(|declaration| {
                        declaration.declared != Declared::Reg
                            && identifier_key(&declaration.name) == identifier_key(text)
                    })
                {
                    self.udp_error(
                        loc,
                        format!("`{text}` is declared twice as a port of the primitive `{name}`"),
                    );
                }
                declarations.push(Declaration {
                    name: text.to_owned(),
                    declared,
                    loc,
                });
            }
        }
        let listed: Vec<(String, Loc)> = primitive
            .listed_ports()
            .map(|written| {
                (
                    written.first_token_text().unwrap_or_default().to_owned(),
                    self.loc(&written),
                )
            })
            .collect();
        let ports: Vec<Declaration> = if listed.is_empty() {
            declarations.clone()
        } else {
            let mut ports = Vec::new();
            for (port, loc) in listed.iter().cloned() {
                let key = identifier_key(&port);
                // `reg name ;` declares no port: it modifies the output,
                // and may stand before the `output` declaration.
                let found = declarations.iter().find(|declaration| {
                    declaration.declared != Declared::Reg
                        && identifier_key(&declaration.name) == key
                });
                let Some(found) = found else {
                    self.udp_error(
                        loc,
                        format!(
                            "the port `{port}` of the primitive `{name}` is declared neither \
                             `output` nor `input`"
                        ),
                    );
                    return None;
                };
                ports.push(found.clone());
            }
            for declaration in &declarations {
                let key = identifier_key(&declaration.name);
                let position = listed
                    .iter()
                    .position(|(port, _)| identifier_key(port) == key);
                if declaration.declared == Declared::Reg && position.is_some_and(|at| at > 0) {
                    self.udp_error(
                        declaration.loc,
                        format!(
                            "`{}` is declared `reg` and is no output port of the primitive `{name}`",
                            declaration.name
                        ),
                    );
                }
                if position.is_none() {
                    let keyword = match declaration.declared {
                        Declared::Output { .. } => "`output`",
                        Declared::Input => "`input`",
                        Declared::Reg => "`reg`",
                    };
                    self.udp_error(
                        declaration.loc,
                        format!(
                            "`{}` is declared {keyword} and is no port of the primitive `{name}`",
                            declaration.name
                        ),
                    );
                }
            }
            ports
        };
        // The parser reads `()`, a list the grammar does not give.
        let Some(first) = ports.first() else {
            let loc = self.loc(node);
            self.udp_error(
                loc,
                format!(
                    "the primitive `{name}` declares no port, and its first port is its output"
                ),
            );
            return None;
        };
        if ports.len() == 1 {
            self.udp_error(
                first.loc,
                format!("the primitive `{name}` declares no input port"),
            );
        }
        let mut reg = match first.declared {
            Declared::Output { reg } => reg,
            Declared::Input | Declared::Reg => {
                self.udp_error(
                    first.loc,
                    format!(
                        "the first port of a primitive is its output, and `{}` is declared \
                         `{}`",
                        first.name,
                        match first.declared {
                            Declared::Reg => "reg",
                            _ => "input",
                        }
                    ),
                );
                return None;
            }
        };
        let key = identifier_key(&first.name);
        if declarations.iter().any(|declaration| {
            declaration.declared == Declared::Reg && identifier_key(&declaration.name) == key
        }) {
            reg = true;
        }
        let mut inputs = Vec::new();
        for port in ports.iter().skip(1) {
            match port.declared {
                Declared::Input => inputs.push(port.name.clone()),
                Declared::Output { .. } => self.udp_error(
                    port.loc,
                    format!(
                        "`{}` is a second output port of the primitive `{name}`",
                        port.name
                    ),
                ),
                Declared::Reg => self.udp_error(
                    port.loc,
                    format!(
                        "`{}` is declared `reg` and is no output port of the primitive `{name}`",
                        port.name
                    ),
                ),
            }
        }
        Some(Ports {
            output: first.name.clone(),
            reg,
            inputs,
        })
    }

    /// The first value the `initial` statement gives the output: a bit
    /// that is 0, 1 or x, `1'b0`, `1'b1` or `1'bx`, which a wider literal
    /// of 0 or 1 gives too, as both references read it.
    fn primitive_initial(
        &mut self,
        initial: &SyntaxNode,
        ports: &Ports,
        name: &str,
    ) -> Option<Const> {
        if !ports.reg {
            self.udp_error(
                self.word_loc(initial),
                format!(
                    "`initial` gives the output of a sequential primitive its first value, and \
                     the output of the primitive `{name}` is not declared `reg`"
                ),
            );
        }
        let written = initial.child_node(NAME)?;
        let text = written.first_token_text().unwrap_or_default();
        if identifier_key(text) != identifier_key(&ports.output) {
            self.udp_error(
                self.loc(&written),
                format!("`{text}` is not the output port of the primitive `{name}`"),
            );
            return None;
        }
        let number = initial.child_node(NUMBER)?;
        let value = match self.number(&number) {
            Const::Int { value, .. } => value,
            _ => return None,
        };
        let bit = if value.width() == 1 {
            value.bit(0)
        } else {
            match value.to_u64() {
                Some(0) => Bit::Zero,
                Some(1) => Bit::One,
                _ => Bit::Z,
            }
        };
        match bit {
            Bit::Zero | Bit::One => Some(Const::int(u64::from(bit == Bit::One), 1, false)),
            Bit::X => Some(Const::Int {
                value: Vec4::filled(1, Bit::X),
                signed: false,
            }),
            Bit::Z => {
                self.udp_error(
                    self.loc(&number),
                    format!(
                        "the first value of the output of a primitive is `1'b0`, `1'b1` or \
                         `1'bx`, and the primitive `{name}` gives `{}`",
                        number.text()
                    ),
                );
                None
            }
        }
    }

    /// The rows of the table: one symbol per input, then the output, with
    /// the current state before it in a sequential primitive.
    fn primitive_entries(
        &mut self,
        primitive: &ast::UdpDecl,
        ports: &Ports,
        name: &str,
    ) -> Box<[UdpEntry]> {
        let mut entries = Vec::new();
        // The text of each row in `entries` that a later row is compared
        // with, and where in `entries` it stands.
        let mut compared: Vec<(usize, String)> = Vec::new();
        let mut rows = 0;
        for entry in primitive.entries() {
            rows += 1;
            let loc = self.loc(entry.syntax());
            let groups: Vec<SyntaxNode> = entry.groups().collect();
            let (inputs, state, output) = match groups.as_slice() {
                [inputs, output] if !ports.reg => (inputs, None, output),
                [inputs, state, output] if ports.reg => (inputs, Some(state), output),
                _ => {
                    self.udp_error(
                        loc,
                        if ports.reg {
                            format!(
                                "the output of the primitive `{name}` is declared `reg`, so a \
                                 row of its table gives the inputs, the current state and the \
                                 next state, `0 : 0 : 1`"
                            )
                        } else {
                            format!(
                                "the output of the primitive `{name}` is not declared `reg`, \
                                 so a row of its table gives the inputs and the output alone, \
                                 `0 1 : 1`"
                            )
                        },
                    );
                    continue;
                }
            };
            let Some(inputs) = self.primitive_symbols(inputs, ports.reg, name) else {
                continue;
            };
            if inputs.len() != ports.inputs.len() {
                self.udp_error(
                    loc,
                    format!(
                        "the row gives {} symbols for the {} inputs of the primitive `{name}`",
                        inputs.len(),
                        ports.inputs.len()
                    ),
                );
                continue;
            }
            let state = match state {
                None => None,
                Some(state) => match self.primitive_one(state) {
                    Some((Written::Level(level), _)) => Some(level),
                    _ => {
                        self.udp_error(
                            self.loc(state),
                            "the current state of a row is one level symbol, `0`, `1`, `x`, `b` \
                             or `?`"
                                .to_owned(),
                        );
                        continue;
                    }
                },
            };
            let next = match self.primitive_one(output) {
                Some((
                    Written::Level(level @ (UdpLevel::Zero | UdpLevel::One | UdpLevel::Unknown)),
                    _,
                )) => Some(UdpNext::Level(level)),
                Some((Written::Dash, _)) if ports.reg => Some(UdpNext::Hold),
                _ => None,
            };
            let Some(output) = next else {
                self.udp_error(
                    self.loc(output),
                    if ports.reg {
                        "the next state of a row is `0`, `1`, `x` or `-` for no change".to_owned()
                    } else {
                        "the output of a row of a combinational primitive is `0`, `1` or `x`"
                            .to_owned()
                    },
                );
                continue;
            };
            let row = UdpEntry {
                inputs,
                state,
                output,
                loc,
            };
            // A row is reported once: one that breaks the rule for inputs
            // that are all `x` is compared with no other.
            if known_from_unknown_inputs(&row) {
                self.udp_error(
                    loc,
                    format!(
                        "a row of the primitive `{name}` writes `x` for every input, so its \
                         output is `x`, and it gives `{}` (IEEE 1800-2017 §29.3.4)",
                        row.output.text()
                    ),
                );
            } else {
                let text = row_text(entry.syntax());
                if let Some((_, earlier)) = compared
                    .iter()
                    .find(|(at, _)| conflict(&entries[*at], &row))
                {
                    self.udp_error(
                        loc,
                        format!(
                            "the rows `{earlier}` and `{text}` of the primitive `{name}` match \
                             the same inputs and current state and give different outputs (IEEE \
                             1800-2017 §29.3.4)"
                        ),
                    );
                }
                compared.push((entries.len(), text));
            }
            entries.push(row);
        }
        if rows == 0 {
            if let Some(table) = primitive.syntax().descendant(UDP_TABLE) {
                self.udp_error(
                    self.word_loc(&table),
                    format!("the table of the primitive `{name}` is empty"),
                );
            }
        }
        entries.into_boxed_slice()
    }

    /// The input list of a row: a level symbol for each input, and in a
    /// sequential primitive an edge indicator for one input at most.
    fn primitive_symbols(
        &mut self,
        group: &SyntaxNode,
        sequential: bool,
        name: &str,
    ) -> Option<Box<[UdpSymbol]>> {
        let tokens: Vec<SyntaxToken> = group
            .descendant_tokens()
            .filter(|token| !token.is_trivia())
            .collect();
        let mut symbols: Vec<UdpSymbol> = Vec::new();
        let mut edge_at = false;
        let mut index = 0;
        while let Some(token) = tokens.get(index) {
            index += 1;
            let loc = self.token_loc(token);
            // A row written `01` is one number to the lexer and two level
            // symbols to the table.
            if token.kind() == INT_NUMBER {
                if let Some(run) = levels(token) {
                    symbols.extend(run.into_iter().map(UdpSymbol::Level));
                    continue;
                }
            }
            let symbol = if token.kind() == LPAREN {
                self.primitive_indicator(&tokens, &mut index, loc)?
            } else {
                match written(token) {
                    Some(Written::Level(level)) => UdpSymbol::Level(level),
                    Some(Written::Edge(edge)) => UdpSymbol::Edge(edge),
                    Some(Written::Dash) => {
                        self.udp_error(
                            loc,
                            "`-` gives the next state of a row of a sequential primitive alone"
                                .to_owned(),
                        );
                        return None;
                    }
                    None => {
                        self.udp_error(
                            loc,
                            format!(
                                "`{}` is no symbol of the table of a primitive, and the \
                                 primitive `{name}` gives it",
                                token.text()
                            ),
                        );
                        return None;
                    }
                }
            };
            if let UdpSymbol::Edge(written) = symbol {
                if !sequential {
                    self.udp_error(
                        loc,
                        format!(
                            "a row of a combinational primitive gives a level for each input, \
                             and the primitive `{name}` gives `{}`",
                            written.text()
                        ),
                    );
                    return None;
                }
                if edge_at {
                    self.udp_error(
                        loc,
                        "one input of a row of a primitive's table gives an edge".to_owned(),
                    );
                    return None;
                }
                edge_at = true;
            }
            symbols.push(symbol);
        }
        Some(symbols.into_boxed_slice())
    }

    /// The edge indicator a left parenthesis opens: two level symbols in
    /// parentheses, `(01)`, `(x1)` or `(B1)`. `index` stands past its
    /// right parenthesis once it is read.
    fn primitive_indicator(
        &mut self,
        tokens: &[SyntaxToken],
        index: &mut usize,
        loc: Loc,
    ) -> Option<UdpSymbol> {
        let mut pair: Vec<UdpLevel> = Vec::new();
        let mut closed = false;
        while let Some(inner) = tokens.get(*index) {
            *index += 1;
            if inner.kind() == RPAREN {
                closed = true;
                break;
            }
            match levels(inner) {
                Some(written) => pair.extend(written),
                None => {
                    self.udp_error(
                        self.token_loc(inner),
                        "an edge indicator in parentheses gives two level symbols, `(01)`"
                            .to_owned(),
                    );
                    return None;
                }
            }
        }
        if !closed || pair.len() != 2 {
            self.udp_error(
                loc,
                "an edge indicator in parentheses gives two level symbols, `(01)`".to_owned(),
            );
            return None;
        }
        Some(UdpSymbol::Edge(UdpEdge::Transition(pair[0], pair[1])))
    }

    /// The one symbol a group writes, with where it stands.
    fn primitive_one(&self, group: &SyntaxNode) -> Option<(Written, Loc)> {
        let mut tokens = group.descendant_tokens().filter(|token| !token.is_trivia());
        let token = tokens.next()?;
        if tokens.next().is_some() {
            return None;
        }
        Some((written(&token)?, self.token_loc(&token)))
    }

    fn udp_error(&mut self, loc: Loc, message: String) {
        self.error(Code::Udp, loc, message);
    }
}
