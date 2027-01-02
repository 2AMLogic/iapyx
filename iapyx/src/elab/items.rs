//! The items of a body that do something: processes, continuous
//! assignments and instantiations.

use std::collections::{BTreeMap, HashMap};

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::SyntaxKind::{self, *};
use iapyx_syntax::SyntaxNode;

use super::array::{self, whole, PortShape};
use super::expr::AssignmentKind;
use super::hierarchical::Check;
use super::pattern_target::PatternAssignment;
use super::plan::ArrayElement;
use super::{Ctx, DefId, Elaborator, ImplicitNets, PortExpression};
use crate::body_rules::{self, Body};
use crate::connections::{match_connections, Matched, Reached, Refusal};
use crate::design::{
    Assign, Charge, Code, Connection, Construct, DefKind, Delay, Diagnostic, Dim, Direction, Drive,
    Expr, ExprId, ExprKind, GateKind, Instance, InstanceId, Loc, NetProps, NetType, ObjKind,
    ObjectId, Port, Process, ProcessKind, Section, Select, StmtId, Strength, VectorKind,
};
use crate::typing::data_type::DataType;
use crate::typing::pattern_target::PatternTarget;
use crate::typing::scope::identifier_key;

/// Output and bidirectional terminals take net destinations (§28).
pub(super) fn gate_drives(kind: GateKind, index: usize, count: usize) -> bool {
    match kind {
        GateKind::Buf | GateKind::Not => index + 1 < count,
        GateKind::Pullup | GateKind::Pulldown => true,
        GateKind::Tran
        | GateKind::Tranif0
        | GateKind::Tranif1
        | GateKind::Rtran
        | GateKind::Rtranif0
        | GateKind::Rtranif1 => index < 2,
        _ => index < kind.outputs().0,
    }
}

impl Elaborator<'_> {
    /// A continuous assignment: a process with one assignment per `lvalue
    /// = expression` (IEEE 1364-2005 §6.1).
    pub(crate) fn continuous_assign(&mut self, ctx: Ctx, node: &SyntaxNode) {
        let loc = self.loc(node);
        let drive = self.drive_strength(node);
        let delay = node.child_node(DELAY).map(|delay| self.delay(ctx, &delay));
        let mut assigns = Vec::new();
        for pair in node.child_nodes(NET_ASSIGN) {
            let loc = self.loc(&pair);
            let Some(target) = pair
                .child_node(LVALUE)
                .and_then(|lvalue| lvalue.children().next())
            else {
                continue;
            };
            let destination = Ctx {
                implicit_nets: ImplicitNets::Target,
                fold_selects: true,
                ..ctx
            };
            let pattern = PatternTarget::cast(&target).is_some();
            let lhs = if pattern {
                self.lower_pattern_target(destination, &target)
            } else {
                self.assignment_target(destination, &target)
            };
            let rhs = match ast::exprs(&pair).next() {
                Some(value) => {
                    let rhs = self.lower_expr(ctx, &value);
                    if pattern {
                        self.check_pattern_assignment(PatternAssignment {
                            ctx,
                            kind: AssignmentKind::Net,
                            lhs,
                            rhs,
                            target,
                            value,
                        });
                    } else {
                        self.check_assignment_type(ctx, AssignmentKind::Net, lhs, &value, rhs);
                    }
                    rhs
                }
                None => {
                    self.unsupported(
                        Section::ContinuousAssign,
                        loc,
                        "an assignment without a right-hand side",
                    );
                    continue;
                }
            };
            assigns.push(Assign { lhs, rhs, loc });
        }
        if assigns.is_empty() {
            return;
        }
        self.builder.add_process(Process {
            kind: ProcessKind::Continuous {
                assigns: assigns.into_boxed_slice(),
                drive,
                delay,
            },
            instance: ctx.instance,
            scope: ctx.scope,
            loc,
        });
    }

    /// The assignment a net or variable declaration carries, `wire w = a`
    /// or `reg r = 0`. A variable initializer runs before processes start
    /// (docs/specs/scheduling.md §S4).
    pub(crate) fn declaration_assignments(&mut self, ctx: Ctx, node: &SyntaxNode, variable: bool) {
        for item in node.child_nodes(DECL_ITEM) {
            if let Some(value) = ast::exprs(&item).next() {
                self.declaration_assignment(ctx, &item, &value, variable);
            }
        }
    }

    /// The assignment one declared name carries, `wire w = a`, `reg r = 0`
    /// or the default of an input port: a variable takes a blocking
    /// assignment of a process that runs before the others, a net a
    /// continuous assignment.
    pub(super) fn declaration_assignment(
        &mut self,
        ctx: Ctx,
        item: &SyntaxNode,
        value: &SyntaxNode,
        variable: bool,
    ) {
        let Some(name) = item.child_node(NAME) else {
            return;
        };
        let loc = self.loc(item);
        let Some(object) = name
            .first_token_text()
            .and_then(|name| self.lookup(ctx, name))
        else {
            return;
        };
        let target = self.builder.add_expr(Expr {
            kind: ExprKind::Ref(object),
            loc: self.loc(&name),
        });
        let rhs = self.lower_expr(ctx, value);
        let assignment = if variable {
            AssignmentKind::Procedural
        } else {
            AssignmentKind::Net
        };
        self.check_assignment_type(ctx, assignment, target, value, rhs);
        let kind = match assignment {
            AssignmentKind::Procedural => {
                let body = self.builder.add_stmt(crate::design::Stmt {
                    kind: crate::design::StmtKind::Assign {
                        blocking: true,
                        lhs: target,
                        rhs,
                        control: None,
                    },
                    loc,
                });
                ProcessKind::Procedural {
                    construct: Construct::VariableInit,
                    body,
                }
            }
            AssignmentKind::Net => ProcessKind::Continuous {
                assigns: vec![Assign {
                    lhs: target,
                    rhs,
                    loc,
                }]
                .into_boxed_slice(),
                drive: None,
                delay: None,
            },
        };
        self.builder.add_process(Process {
            kind,
            instance: ctx.instance,
            scope: ctx.scope,
            loc,
        });
    }

    /// The blocking assignment the initializer of a `for` header's
    /// declaration stands for, `name = value` (IEEE 1800 §12.7.1), and the
    /// one the declaration assignment of an automatic variable of a block
    /// stands for (§6.21). `None` for an item the declaration does not
    /// initialize.
    pub(crate) fn header_initializer(&mut self, ctx: Ctx, item: &SyntaxNode) -> Option<StmtId> {
        let value = ast::exprs(item).next()?;
        let name = item.child_node(NAME)?;
        let object = name
            .first_token_text()
            .and_then(|name| self.lookup(ctx, name))?;
        let target = self.builder.add_expr(Expr {
            kind: ExprKind::Ref(object),
            loc: self.loc(&name),
        });
        let rhs = self.lower_expr(ctx, &value);
        self.check_assignment_type(ctx, AssignmentKind::Procedural, target, &value, rhs);
        Some(self.builder.add_stmt(crate::design::Stmt {
            kind: crate::design::StmtKind::Assign {
                blocking: true,
                lhs: target,
                rhs,
                control: None,
            },
            loc: self.loc(item),
        }))
    }

    /// A procedural process: an `initial`, a `final` or an `always`
    /// construct, with the delay or event control that opens it (IEEE
    /// 1364-2005 clause 9; IEEE 1800 §9.2). The rules of its statement that
    /// need neither a type nor a scope, those of a `break`, a `continue`
    /// and a `return`, are read once from its syntax before it is lowered.
    pub(crate) fn process(&mut self, ctx: Ctx, node: SyntaxNode) {
        let loc = self.loc(&node);
        let construct = match node.first_token_text() {
            Some("initial") => Construct::Initial,
            Some("final") => Construct::Final,
            Some("always") => Construct::Always,
            Some("always_comb") => Construct::AlwaysComb,
            Some("always_ff") => Construct::AlwaysFF,
            Some("always_latch") => Construct::AlwaysLatch,
            _ => return,
        };
        let Some(statement) = node
            .children()
            .find(|child| matches!(child.kind(), STMT | NULL_STMT))
        else {
            return;
        };
        let ctx = Ctx {
            in_process: true,
            body: if construct == Construct::Final {
                Body::Final
            } else {
                Body::Process
            },
            ..ctx
        };
        let enclosing = self.refusals.replace(body_rules::refusals(
            ctx.body,
            std::iter::once(ast::Stmt::from_syntax(statement.clone())),
        ));
        let body = match node
            .children()
            .find(|child| matches!(child.kind(), DELAY_CONTROL | EVENT_CONTROL))
        {
            Some(control) => {
                let inner = self.lower_stmt(ctx, &statement);
                self.control_statement(ctx, &control, Some(inner))
            }
            None => self.lower_stmt(ctx, &statement),
        };
        self.refusals = enclosing;
        self.builder.add_process(Process {
            kind: ProcessKind::Procedural { construct, body },
            instance: ctx.instance,
            scope: ctx.scope,
            loc,
        });
    }

    /// Lower connections in the instantiating scope. A primitive binds its
    /// terminals once the instance exists. A module waits for its port
    /// declarations ([`Self::split_array_ports`]).
    pub(super) fn instance_inputs(
        &mut self,
        ctx: Ctx,
        def: DefId,
        node: &SyntaxNode,
        instantiation: &ast::Instantiation,
        array: bool,
    ) -> (Vec<Connection>, Option<Delay>) {
        let instance = ast::Instance::from_syntax(node.clone());
        let connection = ctx.connection(array);
        if self.design().def(def).kind == DefKind::Udp {
            let terminals = self.primitive_terminals(connection, node, &instance, def);
            (terminals, self.primitive_delay(ctx, instantiation))
        } else {
            (self.connections(connection, &instance, def), None)
        }
    }

    /// The delay of an instance of a user-defined primitive (IEEE 1800-2017
    /// A.5.4 `udp_instantiation`, `delay2`), lowered in the instantiating
    /// scope. The parser does not know that the name is a primitive's: it
    /// reads `#1`, `#(1:2:3)` and what follows a drive strength as a delay,
    /// and `#(5)` and `#(3, 4)` as a parameter value assignment.
    fn primitive_delay(&mut self, ctx: Ctx, inst: &ast::Instantiation) -> Option<Delay> {
        let delay = inst.syntax().child_node(DELAY);
        let params = inst.params();
        if let (Some(_), Some(second)) = (&delay, &params) {
            self.error(
                Code::Udp,
                self.loc(second),
                "an instance of a primitive takes one delay".to_owned(),
            );
            return None;
        }
        let (node, values): (SyntaxNode, Vec<SyntaxNode>) = match (delay, params) {
            (Some(delay), _) => {
                let values = ast::exprs(&delay).collect();
                (delay, values)
            }
            (None, Some(params)) => {
                let entries: Vec<SyntaxNode> = params
                    .child_node(PARAM_VALUE_LIST)
                    .map_or_else(Vec::new, |list| list.child_nodes(PARAM_VALUE).collect());
                let mut values = Vec::new();
                for entry in entries {
                    let named = entry.first_token().is_some_and(|token| token.kind() == DOT);
                    let problem = if named {
                        "a delay of a primitive instance is written by position, not by name"
                    } else if entry.child_node(DATA_TYPE).is_some() {
                        "a data type is no delay of a primitive instance"
                    } else {
                        values.extend(ast::exprs(&entry).next());
                        continue;
                    };
                    self.error(Code::Udp, self.loc(&entry), problem.to_owned());
                    return None;
                }
                (params, values)
            }
            (None, None) => return None,
        };
        if values.len() > 2 {
            self.error(
                Code::Udp,
                self.loc(&node),
                format!(
                    "an instance of a primitive takes at most two delays, rise and fall, \
                     and has {}",
                    values.len()
                ),
            );
            return None;
        }
        if values.is_empty() {
            return None;
        }
        let values: Vec<ExprId> = values
            .iter()
            .map(|value| self.lower_expr(ctx, value))
            .collect();
        Some(Delay {
            values: values.into_boxed_slice(),
        })
    }

    /// A bare name in a connection can declare an implicit net. Literal
    /// tokens have no syntax node and lower directly to their expression.
    fn connection_expr(&mut self, ctx: Ctx, written: &ast::Expr, driven: bool) -> Option<ExprId> {
        // The elements of an instance array share one evaluation of an
        // actual that calls a function: it is lowered once, and every
        // element connects, or selects from, that one expression.
        let shared = written
            .node()
            .filter(|_| ctx.array_actual)
            .map(|node| (ctx.scope, self.loc(node)));
        if let Some(expr) = shared.and_then(|key| self.array_calls.get(&key)) {
            return Some(*expr);
        }
        let expr = match written.node() {
            Some(node) => {
                let implicit_nets = ImplicitNets::connection(driven);
                let expr = self.lower_expr(ctx.with_implicit_nets(implicit_nets), node);
                if ctx.array_actual {
                    let valid = !self.calls_a_system_task(expr)
                        && self.validate_array_actual(ctx, node, expr);
                    self.fixed_slices.clear();
                    if !valid {
                        return None;
                    }
                }
                expr
            }
            None => self.written(ctx, written),
        };
        if driven && ctx.array_actual {
            if let Some(select) = self.unresolved_destination_select(expr) {
                let destination = self.design().expr(select);
                let loc = destination.loc;
                let (kind, selector) = match destination.kind {
                    ExprKind::Select {
                        select: Select::Bit(_),
                        ..
                    } => ("bit select", "index"),
                    _ => ("indexed part-select", "base"),
                };
                let text = self.design().expr_text(select);
                self.error(
                    Code::Connection,
                    loc,
                    format!("{kind} `{text}` driven by an instance array requires a known constant {selector}"),
                );
                return None;
            }
        }
        if let Some(key) = shared {
            let calls = self
                .design()
                .walk_expr(expr)
                .into_iter()
                .any(|expr| matches!(expr.kind, ExprKind::Call { .. }));
            if calls {
                self.array_calls.insert(key, expr);
            }
        }
        Some(expr)
    }

    /// Validate an output or inout before distributing it across an array.
    /// A single output retains the written expression for error recovery.
    /// An inout with an invalid destination cannot form a net connection.
    /// `written` is where the expression was written, when it has a node.
    fn driven_actual(
        &mut self,
        ctx: Ctx,
        expr: ExprId,
        written: Option<&SyntaxNode>,
        port: Option<&Port>,
    ) -> Option<ExprId> {
        if self.check_writable_target(expr) {
            if self.is_lvalue(expr) {
                // The operands are those of a concatenation that is
                // assigned to (IEEE 1800 §11.4.12, §23.3.3).
                self.check_concatenation_target(ctx, expr);
                return Some(expr);
            }
            // A concatenation with an operand no destination takes, a number
            // or a `real` among them, is read as a value first: what is
            // wrong with the operand is the one error of the connection.
            if let (true, Some(node)) = (
                matches!(self.design().expr(expr).kind, ExprKind::Concat(_)),
                written,
            ) {
                self.check_value(ctx, node, expr, None, Code::Assignment);
            }
            let text = self.design().expr_text(expr);
            let message = match port {
                Some(port) => format!("`{text}` cannot take the value of the port `{}`", port.name),
                None => format!("`{text}` cannot take the output of the gate"),
            };
            self.actual_error(expr, Code::Connection, message);
        }
        let inout = port.is_some_and(|port| port.direction == Some(Direction::Inout));
        (!ctx.array_actual && !inout).then_some(expr)
    }

    /// A terminal a gate or a user-defined primitive reads is a value (IEEE
    /// 1800 §28.3.6, clause 29), typed where it is written.
    fn input_terminal(
        &mut self,
        ctx: Ctx,
        written: &ast::Expr,
        expr: Option<ExprId>,
    ) -> Option<ExprId> {
        if let (Some(expr), Some(node)) = (expr, written.node()) {
            self.check_value(ctx, node, expr, None, Code::Assignment);
        }
        expr
    }

    /// The terminals of an instance of a user-defined primitive, one for
    /// each it takes. A list of named connections, which the grammar of
    /// `udp_instance` does not write and both pinned references read, binds
    /// by the primitive's own port names. `.*`, which Icarus Verilog
    /// refuses, is an error.
    fn primitive_terminals(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        instance: &ast::Instance,
        def: DefId,
    ) -> Vec<Connection> {
        let written: Vec<ast::PortConnection> = instance
            .connections()
            .map_or_else(Vec::new, |list| list.connections().collect());
        let name = self.design().def(def).name.clone();
        let ports = self.design().udp(def).map(|udp| {
            std::iter::once((&udp.output, Direction::Output))
                .chain(udp.inputs.iter().map(|input| (input, Direction::Input)))
                .map(|(port, direction)| Port {
                    name: port.clone(),
                    object: Some(port.clone()),
                    members: Vec::new(),
                    direction: Some(direction),
                    default: false,
                    loc: udp.loc,
                })
                .collect::<Vec<Port>>()
        });
        if let Some(wildcard) = written.iter().find(|connection| connection.is_wildcard()) {
            self.error(
                Code::Udp,
                self.loc(wildcard.syntax()),
                format!("`.*` does not connect the terminals of the primitive `{name}`"),
            );
            return Vec::new();
        }
        if let Some(ports) = &ports {
            if written.len() != ports.len() {
                self.error(
                    Code::Udp,
                    self.name_loc(node),
                    format!(
                        "the primitive `{name}` takes {} terminals, and has {}",
                        ports.len(),
                        written.len()
                    ),
                );
            }
        }
        if !written.iter().any(ast::PortConnection::is_named) {
            let output = ports.as_ref().and_then(|ports| ports.first());
            return self.terminals(ctx, &written, output);
        }
        // A primitive whose ports are unknown is in error already, and a
        // name has no terminal to reach.
        match ports {
            Some(ports) => self.named_connections(ctx, instance, def, &ports),
            None => Vec::new(),
        }
    }

    /// The terminals of an instance of a user-defined primitive, in
    /// order, as they are written.
    fn terminals(
        &mut self,
        ctx: Ctx,
        written: &[ast::PortConnection],
        output: Option<&Port>,
    ) -> Vec<Connection> {
        written
            .iter()
            .enumerate()
            .map(|(index, connection)| {
                let node = connection.syntax();
                let expr = connection.expr().and_then(|written| {
                    let expr = self.connection_expr(ctx, &written, index == 0)?;
                    if index == 0 {
                        return self.driven_actual(ctx, expr, written.node(), Some(output?));
                    }
                    self.input_terminal(ctx, &written, Some(expr))
                });
                Connection {
                    port: Some(index as u32),
                    expr,
                    loc: self.loc(node),
                }
            })
            .collect()
    }

    /// What an instance connects to the ports of its definition, by order
    /// or by name: `.name` stands for `.name(name)`, `.name()` connects
    /// nothing and `.*` connects every port left to the object of its name,
    /// an input with a default keeping it where the scope has no name of
    /// the port (IEEE 1364-2005 §12.3; IEEE 1800 §23.3.2, §23.3.2.4).
    /// Positional and named connections are not mixed in one instantiation,
    /// `.*` is written at most once in the connections of an instance
    /// (§23.3.2.4; Annex A, footnote 29), a connection the definition
    /// cannot take is reported where it is written, and a refused
    /// connection connects nothing.
    fn connections(&mut self, ctx: Ctx, instance: &ast::Instance, def: DefId) -> Vec<Connection> {
        let ports: Vec<Port> = self.design().def(def).ports.clone();
        self.named_connections(ctx, instance, def, &ports)
    }

    /// [`Self::connections`] over the ports of `ports`.
    fn named_connections(
        &mut self,
        ctx: Ctx,
        instance: &ast::Instance,
        def: DefId,
        ports: &[Port],
    ) -> Vec<Connection> {
        let mut found: Vec<Option<ExprId>> = vec![None; ports.len()];
        let mut located: Vec<Option<Loc>> = vec![None; ports.len()];
        let Some(list) = instance.connections() else {
            return Vec::new();
        };
        let names: Vec<Option<&str>> = ports
            .iter()
            .map(|port| (!port.name.is_empty()).then(|| identifier_key(&port.name)))
            .collect();
        let matched = match_connections(&list, &names, identifier_key);
        if let Some(mixed) = matched.mixing() {
            self.refused_connection(def, ports, mixed);
        }
        for matched in &matched.connections {
            let node = matched.connection.syntax();
            let loc = self.loc(node);
            if let Some(refusal) = matched.refusal() {
                if refusal != Refusal::Mixed {
                    self.refused_connection(def, ports, matched);
                }
                continue;
            }
            let index = match matched.target {
                Reached::Port(index) => index,
                _ => continue,
            };
            let driven = ports[index]
                .direction
                .is_some_and(|direction| direction.is_driven());
            let written = matched.connection.expr();
            let expr = match written.as_ref() {
                Some(written) => {
                    let node = written.node().cloned();
                    let expr = self.connection_expr(ctx, written, driven);
                    // The port's type is known once the instance's ports are
                    // bound; the actual is typed there, as a value.
                    if let (false, Some(expr), Some(node)) = (driven, expr, node) {
                        self.input_sites.insert(expr, (node, ctx));
                    }
                    expr
                }
                None if matched.connection.is_named() && node.child_node(ARG_LIST).is_none() => {
                    let name = matched.connection.name().unwrap_or_default();
                    self.implicit_connection(ctx, name, self.name_loc(node), false)
                        .map(|object| {
                            self.builder.add_expr(Expr {
                                kind: ExprKind::Ref(object),
                                loc,
                            })
                        })
                }
                None => None,
            };
            located[index] = Some(loc);
            let written = written.as_ref().and_then(|written| written.node());
            found[index] = match expr {
                Some(expr) if driven => self.driven_actual(ctx, expr, written, Some(&ports[index])),
                expr => expr,
            };
        }
        if let Some(wildcard) = matched.connecting_wildcard() {
            let loc = self.loc(matched.connections[wildcard.index].connection.syntax());
            for &index in &wildcard.ports {
                let port = &ports[index];
                if let Some(object) = self.implicit_connection(ctx, &port.name, loc, port.default) {
                    let expr = self.builder.add_expr(Expr {
                        kind: ExprKind::Ref(object),
                        loc,
                    });
                    found[index] = if port.direction.is_some_and(Direction::is_driven) {
                        self.driven_actual(ctx, expr, None, Some(port))
                    } else {
                        Some(expr)
                    };
                    located[index] = Some(loc);
                }
            }
        }
        found
            .into_iter()
            .zip(located)
            .enumerate()
            .map(|(index, (expr, loc))| Connection {
                port: Some(index as u32),
                expr,
                loc: loc.unwrap_or_else(|| Loc::new(self.unit, 0, 0)),
            })
            .collect()
    }

    /// Both `.name` and `.*` require a prior declaration, even in the
    /// instantiating scope. Only a wildcard can leave a missing signal
    /// to the port's default (IEEE 1800 §23.3.2.3, §23.3.2.4).
    fn implicit_connection(
        &mut self,
        ctx: Ctx,
        name: &str,
        loc: Loc,
        default: bool,
    ) -> Option<ObjectId> {
        let (visible, later) = self.visible_value(ctx.connection(false), name, loc);
        match visible {
            Some(declaration) => self.referenced_object(declaration, name, loc),
            None if default => None,
            None => self.missing_object(ctx, name, loc, later),
        }
    }

    /// A connection the definition cannot take (IEEE 1800 §23.3.2),
    /// reported at the connection.
    fn refused_connection(&mut self, def: DefId, ports: &[Port], matched: &Matched) {
        let module = self.design().def(def).name.clone();
        let kind = match self.design().def(def).kind {
            DefKind::Udp => "primitive",
            _ => "module",
        };
        let loc = self.loc(matched.connection.syntax());
        let message = match matched.refusal() {
            Some(Refusal::Mixed) => format!(
                "positional and named port connections shall not be mixed in one instantiation of `{module}`"
            ),
            Some(Refusal::Unnamed) => format!(
                "the {kind} `{module}` has no port `{}`",
                matched.connection.name().unwrap_or_default()
            ),
            Some(Refusal::PastLast) => format!(
                "the instance has more connections than the {kind} `{module}` has ports"
            ),
            Some(Refusal::Twice) => {
                let port = match matched.target {
                    Reached::Port(index) => &ports[index],
                    _ => unreachable!("a connection to a port reached twice names the port"),
                };
                format!("the port `{}` is connected twice", port.name)
            }
            Some(Refusal::WildcardAgain) => format!(
                "`.*` shall appear at most once in the port connections of an instance of `{module}`"
            ),
            None => unreachable!("a connection that connects is not refused"),
        };
        self.error(Code::Connection, loc, message);
    }

    /// Types each actual an input port connects, as the value of an
    /// assignment to the port is typed (IEEE 1800 §23.3.3, §10.8, §10.10):
    /// the port's type, which the instance's parameters complete, is known
    /// here and nowhere before, and it decides what empty braces are. The
    /// ports are split first, so that an actual the split refuses says
    /// nothing more of itself.
    fn type_inputs(&mut self, ctx: Ctx, def: DefId, ports: &[Port]) {
        let inputs: Vec<_> = ports
            .iter()
            .enumerate()
            .filter(|(_, port)| {
                !port
                    .direction
                    .is_some_and(|direction| direction.is_driven())
                    && port.direction != Some(Direction::Ref)
            })
            .filter_map(|(index, port)| {
                let expr = self
                    .design()
                    .instance(ctx.instance)
                    .connections
                    .get(index)
                    .and_then(|connection| connection.expr)?;
                let (node, site) = self.input_sites.get(&expr).cloned()?;
                let target = match self.port_shape(ctx, def, index, port) {
                    Ok(PortShape::Unpacked(array)) => Some(DataType::Array(array)),
                    _ => None,
                };
                Some((node, site, expr, target))
            })
            .collect();
        // The ports are those of the child, and each actual stands in the
        // parent, which another source unit can hold.
        for (node, site, expr, target) in inputs {
            self.in_unit(self.unit_of(site), |elaborator| {
                elaborator.check_value(site, &node, expr, target.as_ref(), Code::Assignment);
            });
        }
    }

    /// Bind in the child scope once its formal types include the instance's
    /// parameter values. Connection expressions already refer to parent objects.
    pub(super) fn bind_ports(&mut self, ctx: Ctx, def: DefId, ports: &[Port]) {
        let mut refs = Vec::new();
        for (index, port) in ports.iter().enumerate() {
            let written = self.port_selects.get(&(def, index)).cloned();
            let by_ref = port.direction == Some(Direction::Ref);
            if self
                .bind_header_port(ctx, index, port, written.as_ref())
                .is_none()
            {
                self.builder.bind_port_select(ctx.instance, index, None);
                // A non-ANSI concatenation missing a direction still keeps
                // its actual. Only a complete ref formal rejects it.
                let ref_expression = by_ref
                    && matches!(
                        written,
                        Some(
                            PortExpression::Select(_)
                                | PortExpression::Concatenation { bindable: true, .. }
                        )
                    );
                if (ref_expression || self.explicit_ports.contains(&port.loc))
                    && index < self.design().instance(ctx.instance).connections.len()
                {
                    self.builder.set_connection(ctx.instance, index, None);
                }
            } else if port.direction == Some(Direction::Inout) {
                self.check_inout_actual(ctx, index);
            } else if by_ref && written.is_none() && !port.object_name().is_empty() {
                refs.push((index, port));
            }
        }
        self.split_array_ports(ctx, def, ports);
        self.check_input_drivers(ctx.instance, ports);
        self.type_inputs(ctx, def, ports);
        // Several slots can bind one formal. Publish their bindings only
        // after comparing the ultimate storage owners of all valid actuals.
        let mut owners = HashMap::new();
        let mut slots = Vec::new();
        for (index, port) in refs {
            let instance = self.design().instance(ctx.instance);
            // Roots have no parent connections, and a port whose actual was
            // reported has none.
            let Some(connection) = instance.connections.get(index) else {
                continue;
            };
            let Some(expr) = connection.expr else {
                let loc = if connection.loc.is_empty() {
                    instance.loc
                } else {
                    connection.loc
                };
                self.error(
                    Code::Connection,
                    loc,
                    format!(
                        "the ref port `{}` requires a variable connection",
                        port.name
                    ),
                );
                continue;
            };
            if let Some(formal) = self.design().lookup(ctx.scope, port.object_name()) {
                let loc = connection.loc;
                if let Some(storage) = self.ref_actual(formal, expr) {
                    let owner = owners.entry(formal).or_insert(Some(storage));
                    if owner.is_some_and(|previous| previous != storage) {
                        *owner = None;
                        self.error(
                            Code::Connection,
                            loc,
                            format!(
                                "ref ports for `{}` must connect to the same variable (conflicting port `{}`)",
                                port.object_name(),
                                port.name
                            ),
                        );
                    }
                    slots.push((index, formal));
                } else {
                    self.builder
                        .bind_ref_port(ctx.instance, index, formal, None);
                }
            }
        }
        for (index, formal) in slots {
            self.builder
                .bind_ref_port(ctx.instance, index, formal, owners[&formal]);
        }
    }

    /// An inout joins nets on both sides (§23.3.3). Check the entire
    /// destination before splitting an array actual. A select's operands
    /// are reads, so only its base needs to be a net.
    pub(super) fn check_inout_actual(&mut self, ctx: Ctx, index: usize) {
        let instance = self.design().instance(ctx.instance);
        let Some(actual) = instance.connections.get(index).and_then(|c| c.expr) else {
            return;
        };
        let mut pending = vec![actual];
        while let Some(part) = pending.pop() {
            let base = self.select_base(part);
            match &self.design().expr(base).kind {
                ExprKind::Concat(parts) if !parts.is_empty() => {
                    pending.extend(parts.iter().rev().copied());
                    continue;
                }
                // The destination check already reports empty braces and
                // real operands, including names resolved through a hierarchy.
                ExprKind::Concat(_) => {}
                ExprKind::Ref(_) if part != actual && self.real_target_operand(part).is_some() => {}
                ExprKind::Ref(id) if matches!(self.design().object(*id).kind, ObjKind::Net(_)) => {
                    continue;
                }
                _ if self.is_name_reference(base) => {
                    self.check_later(ctx, Check::Inout { ctx, index });
                    return;
                }
                ExprKind::Ref(id) if self.design().object(*id).kind.is_variable() => {
                    // Several wildcard connections share a location. Give
                    // each bad port its own diagnostic.
                    let name = &self.design().def(instance.def).ports[index].name;
                    let port = if name.is_empty() {
                        format!("inout port {}", index + 1)
                    } else {
                        format!("inout port `{name}`")
                    };
                    let text = self.design().expr_text(part);
                    self.error(
                        Code::Connection,
                        self.design().expr(part).loc,
                        format!("{port} requires a net lvalue, but `{text}` is a variable"),
                    );
                }
                // Resolution already diagnosed the missing or read-only name.
                _ => {}
            }
            self.builder.set_connection(ctx.instance, index, None);
            return;
        }
    }

    /// Connected inputs drive their local bindings (§23.3.3). A variable
    /// or uwire allows only one such driver per bit (§6.5, §6.6.2).
    /// Header selects address entire rows of the first packed dimension,
    /// so disjoint index ranges suffice even for multidimensional types.
    fn check_input_drivers(&mut self, instance: InstanceId, ports: &[Port]) {
        let mut drivers = BTreeMap::new();
        let mut inserted = Vec::new();
        let inputs = ports
            .iter()
            .enumerate()
            .filter(|(_, port)| port.direction == Some(Direction::Input));
        // A defaulted input has a driver even when left open. Its default
        // has already been lowered, so disconnecting that slot cannot
        // resolve a conflict. Consider it before any aliases.
        let defaults = inputs.clone().filter(|(_, port)| port.default);
        for (slot, port) in defaults.chain(inputs.filter(|(_, port)| !port.default)) {
            let Some(connection) = self.design().instance(instance).connections.get(slot) else {
                continue;
            };
            let loc = match connection.expr {
                Some(_) => connection.loc,
                None if port.default => port.loc,
                None => continue,
            };
            let Some(parts) = self.design().port_parts(instance, slot) else {
                continue;
            };
            inserted.clear();
            let mut conflict = None;
            for (id, selected) in parts {
                let object = self.design().object(id);
                if !object.kind.is_variable() && object.kind != ObjKind::Net(NetType::Uwire) {
                    continue;
                }
                let declared = self.design().r#type(object.ty).select_range();
                let range = selected.bounds().or(declared).unwrap_or(Dim::new(0, 0));
                let (low, high) = range.range().into_inner();
                // Accepted intervals never overlap. Only the last one
                // starting at or before high can intersect this range.
                let mut before = drivers.range((id, i64::MIN)..=(id, high));
                if let Some((&(_, start), &(end, first))) = before.next_back() {
                    if end >= low {
                        let name = &object.name;
                        let target = if declared.is_some() {
                            format!("{name}[{}]", low.max(start))
                        } else {
                            name.clone()
                        };
                        conflict = Some((target, first));
                        break;
                    }
                }
                drivers.insert((id, low), (high, loc));
                inserted.push((id, low));
            }
            if let Some((target, first)) = conflict {
                // Drop the entire actual, including any earlier members
                // of this concatenation. Other slots remain independent.
                for key in &inserted {
                    drivers.remove(key);
                }
                let mut diagnostic = Diagnostic::error(
                    Code::Connection,
                    loc,
                    format!("input connections give `{target}` more than one driver"),
                );
                if first != loc {
                    diagnostic = diagnostic.with_note(first, "the first driver is here");
                }
                self.report(diagnostic);
                self.builder.set_connection(instance, slot, None);
            }
        }
    }

    /// A reference connection shares variable storage without a conversion
    /// (IEEE 1800 §23.3.3). Resolve a forwarded reference to the same owner.
    fn ref_actual(&mut self, formal: ObjectId, expr: ExprId) -> Option<ObjectId> {
        let formal = self.design().object(formal);
        let expression = self.design().expr(expr);
        let loc = expression.loc;
        let name = &formal.name;
        match expression.kind {
            ExprKind::Ref(id) if self.design().object(id).kind.is_variable() => {
                let actual = self.design().object(id);
                let expected = self.design().r#type(formal.ty);
                let supplied = self.design().r#type(actual.ty);
                if !formal.kind.is_variable() || expected.is_error() || supplied.is_error() {
                    return None; // The declaration already reported the error.
                }
                if expected.equivalent(supplied) {
                    return self.design().variable_storage(id);
                }
                let formal_dims = expected.unpacked.len();
                let actual_dims = supplied.unpacked.len();
                let detail = if formal_dims != actual_dims {
                    format!(
                        ". The unpacked dimension count is {formal_dims} for the port and {actual_dims} for the variable"
                    )
                } else if expected.is_vector()
                    && supplied.is_vector()
                    && expected.signed != supplied.signed
                {
                    let (formal_sign, actual_sign) = if expected.signed {
                        ("signed", "unsigned")
                    } else {
                        ("unsigned", "signed")
                    };
                    format!(". The port is {formal_sign} and the variable is {actual_sign}")
                } else {
                    String::new()
                };
                let message = format!(
                    "ref port `{name}` requires a type equivalent to `{expected}` (variable `{}` has type `{supplied}`){detail}",
                    actual.name
                );
                self.error(Code::Connection, loc, message);
            }
            ExprKind::Select { .. } => {
                self.unsupported(
                    Section::Ports,
                    loc,
                    &format!("binding a select to ref port `{name}`"),
                );
            }
            ExprKind::Unsupported if self.is_reference(expr) => {
                let text = self.design().expr_text(expr);
                self.unsupported(
                    Section::Ports,
                    loc,
                    &format!("binding the hierarchical name `{text}` to ref port `{name}`"),
                );
            }
            ExprKind::Unsupported => {}
            _ => self.error(
                Code::Connection,
                loc,
                format!("the ref port `{name}` requires a variable actual"),
            ),
        }
        None
    }

    /// A gate or switch instantiation: an instance of the gate type and a
    /// process that evaluates it, per instance (IEEE 1364-2005 clause 7).
    /// An element of a gate array takes its share of each terminal, a bit
    /// of an actual as wide as the array (IEEE 1800 §28.3.6).
    pub(super) fn lower_gate(
        &mut self,
        ctx: Ctx,
        inst: &ast::Instantiation,
        node: &SyntaxNode,
        name: &str,
        kind: GateKind,
        element: Option<&ArrayElement>,
    ) {
        let instance = ast::Instance::from_syntax(node.clone());
        let drive = self.drive_strength(inst.syntax());
        let delay = inst
            .syntax()
            .child_node(DELAY)
            .map(|delay| self.delay(ctx, &delay));
        let Some(def) = self.defs.get(kind.name()).copied() else {
            return;
        };
        let loc = self.name_loc(node);
        let (fewest, most) = kind.terminals();
        let Some(list) = instance.connections() else {
            return;
        };
        let connections: Vec<ast::PortConnection> = list.connections().collect();
        let count = connections.len();
        if count < fewest || most.is_some_and(|most| count > most) {
            let takes = match most {
                Some(most) if most == fewest => format!("takes {fewest} terminals"),
                Some(most) => format!("takes {fewest} to {most} terminals"),
                None => format!("takes at least {fewest} terminals"),
            };
            self.error(
                Code::Gate,
                loc,
                format!("the gate `{}` {takes}, and has {count}", kind.name()),
            );
        }
        let ctx = ctx.connection(element.is_some());
        let mut terminals = Vec::new();
        for (index, connection) in connections.iter().enumerate() {
            let loc = self.loc(connection.syntax());
            let driven = gate_drives(kind, index, count);
            terminals.push(Connection {
                port: Some(index as u32),
                expr: self.gate_terminal_expr(ctx, kind, connection, loc, driven),
                loc,
            });
        }
        let gate = self.builder.add_instance(Instance {
            def,
            name: name.to_owned(),
            parent: Some(ctx.instance),
            parent_scope: Some(ctx.scope),
            children: Vec::new(),
            scope: None,
            processes: Vec::new(),
            paths: Vec::new(),
            pulse_styles: Vec::new(),
            timing_checks: Vec::new(),
            clocking_blocks: Vec::new(),
            default_clocking: None,
            connections: terminals,
            delay: None,
            time_scale: None,
            loc,
        });
        self.bind_terminals(ctx, gate, element);
        self.builder.add_process(Process {
            kind: ProcessKind::Gate {
                instance: gate,
                drive,
                delay: delay.clone(),
            },
            instance: ctx.instance,
            scope: ctx.scope,
            loc,
        });
    }

    fn gate_terminal_expr(
        &mut self,
        ctx: Ctx,
        kind: GateKind,
        connection: &ast::PortConnection,
        loc: Loc,
        driven: bool,
    ) -> Option<ExprId> {
        let problem = if connection.is_named() {
            "requires positional terminals"
        } else if let Some(written) = connection.expr() {
            let expr = self.connection_expr(ctx, &written, driven)?;
            return if driven {
                self.driven_actual(ctx, expr, written.node(), None)
            } else {
                self.input_terminal(ctx, &written, Some(expr))
            };
        } else {
            "requires an expression for each terminal"
        };
        let message = format!("the gate `{}` {problem}", kind.name());
        if self.report(Diagnostic::error(Code::Gate, loc, message)) {
            self.builder.add_unread(loc);
        }
        None
    }

    /// Bind after the instance has an ID so that a check waiting on a
    /// hierarchical name can disconnect the same terminal once it resolves.
    /// Only single instances read hierarchical names in connections.
    pub(super) fn bind_terminals(
        &mut self,
        ctx: Ctx,
        instance: InstanceId,
        element: Option<&ArrayElement>,
    ) {
        for index in 0..self.design().instance(instance).connections.len() {
            let terminal = &self.design().instance(instance).connections[index];
            if terminal.expr.is_some_and(|expr| self.awaits_type(expr)) {
                self.check_later(ctx, Check::Terminal { instance, index });
            } else {
                self.check_terminal(instance, index, element);
            }
        }
    }

    /// Gates and user-defined primitives have one-bit terminals. Reject
    /// unpacked arrays before splitting a packed value among the elements.
    pub(super) fn check_terminal(
        &mut self,
        instance: InstanceId,
        index: usize,
        element: Option<&ArrayElement>,
    ) {
        let inst = self.design().instance(instance);
        let terminal = &inst.connections[index];
        let Some(actual) = terminal.expr else { return };
        let loc = terminal.loc;
        let def = self.design().def(inst.def);
        let (kind, clause) = match def.kind {
            DefKind::Gate(_) => ("gate", "IEEE 1800 §28.3.6"),
            DefKind::Udp => ("primitive", "IEEE 1800 clause 29"),
            _ => unreachable!("only gates and primitives have terminals"),
        };
        if let Some(dims) = self.array_dims_of(actual) {
            let name = &def.name;
            let text = self.design().expr_text(actual);
            self.error(
                Code::Connection,
                loc,
                format!(
                    "a terminal of the {kind} `{name}` takes a value with no unpacked \
                     dimension, and `{text}` has `{dims}` ({clause})"
                ),
            );
            self.builder.set_connection(instance, index, None);
        } else if let Some(element) = element {
            let share = match self.array_share(actual, 1, element, loc) {
                array::Share::Whole => return,
                array::Share::Part(part) => Some(part),
                array::Share::Unconnected => None,
                array::Share::Mismatch(found) => {
                    let text = self.design().expr_text(actual);
                    self.error(
                        Code::Connection,
                        loc,
                        format!(
                            "a terminal of a {kind} array of {} {kind}s takes `1` bit, to each {kind}, or `{}` bits, split between them, and `{text}` has {found}",
                            element.count,
                            whole(1, element),
                        ),
                    );
                    None
                }
            };
            self.builder.set_connection(instance, index, share);
        }
    }

    // ---- strengths and delays -------------------------------------------

    /// A net's strength, charge, delay and vector kind, as its declaration
    /// gives them.
    pub(crate) fn net_props(&mut self, ctx: Ctx, node: &SyntaxNode) -> Option<NetProps> {
        let drive = self.drive_strength(node);
        let charge = node.child_node(CHARGE_STRENGTH).and_then(|charge| {
            charge
                .descendant_tokens()
                .find_map(|token| match token.kind() {
                    KW_small => Some(Charge::Small),
                    KW_medium => Some(Charge::Medium),
                    KW_large => Some(Charge::Large),
                    _ => None,
                })
        });
        let delay = node.child_node(DELAY).map(|delay| self.delay(ctx, &delay));
        let vector = node.child_node(VECTOR_KIND).and_then(|kind| {
            kind.first_token().map(|token| {
                if token.kind() == KW_vectored {
                    VectorKind::Vectored
                } else {
                    VectorKind::Scalared
                }
            })
        });
        (drive.is_some() || charge.is_some() || delay.is_some() || vector.is_some()).then_some(
            NetProps {
                drive,
                charge,
                delay,
                vector,
            },
        )
    }

    /// The drive strength a declaration, an assignment or a gate
    /// instantiation names (IEEE 1364-2005 §7.10).
    pub(crate) fn drive_strength(&mut self, node: &SyntaxNode) -> Option<Drive> {
        let node = node.child_node(DRIVE_STRENGTH)?;
        let mut strength0 = None;
        let mut strength1 = None;
        for token in node.descendant_tokens() {
            let strength = strength_of(token.kind());
            match token.kind() {
                KW_highz0 => strength0 = Some(Strength::HighZ),
                KW_highz1 => strength1 = Some(Strength::HighZ),
                KW_strong0 | KW_pull0 | KW_weak0 | KW_supply0 => strength0 = strength,
                KW_strong1 | KW_pull1 | KW_weak1 | KW_supply1 => strength1 = strength,
                _ => {}
            }
        }
        // A `pullup` or `pulldown` names one level (IEEE 1364-2005 §7.8);
        // the side it does not drive stays high impedance.
        if strength0.is_none() && strength1.is_none() {
            return None;
        }
        Some(Drive::new(
            strength0.unwrap_or(Strength::HighZ),
            strength1.unwrap_or(Strength::HighZ),
        ))
    }
}

/// A strength keyword's level.
fn strength_of(kind: SyntaxKind) -> Option<Strength> {
    Some(match kind {
        KW_supply0 | KW_supply1 => Strength::Supply,
        KW_strong0 | KW_strong1 => Strength::Strong,
        KW_pull0 | KW_pull1 => Strength::Pull,
        KW_weak0 | KW_weak1 => Strength::Weak,
        _ => return None,
    })
}
