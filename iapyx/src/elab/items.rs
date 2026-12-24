//! The items of a body that do something: processes, continuous
//! assignments and instantiations.

use std::collections::HashMap;

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::SyntaxKind::{self, *};
use iapyx_syntax::SyntaxNode;

use super::array::{self, whole};
use super::hierarchical::HierarchicalNames;
use super::{Ctx, DefId, Elaborator, PortExpression};
use crate::connections::{match_connections, Matched, Reached, Refusal};
use crate::design::{
    Assign, Charge, Code, Connection, Construct, DefKind, Diagnostic, Direction, Drive, Expr,
    ExprId, ExprKind, GateKind, Instance, Loc, NetProps, ObjKind, ObjectId, Override, Port,
    Process, ProcessKind, Section, Select, StmtId, Strength, VectorKind,
};
use crate::typing::scope::identifier_key;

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
            let lhs = self.assignment_target(ctx, &target, true);
            let rhs = match ast::exprs(&pair).next() {
                Some(rhs) => self.lower_expr(ctx, &rhs),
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
        if variable {
            self.check_assignment_type(ctx, target, value, rhs);
        }
        let kind = if variable {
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
        } else {
            ProcessKind::Continuous {
                assigns: vec![Assign {
                    lhs: target,
                    rhs,
                    loc,
                }]
                .into_boxed_slice(),
                drive: None,
                delay: None,
            }
        };
        self.builder.add_process(Process {
            kind,
            instance: ctx.instance,
            scope: ctx.scope,
            loc,
        });
    }

    /// The blocking assignment the initializer of a `for` header's
    /// declaration stands for, `name = value` (IEEE 1800 §12.7.1). `None`
    /// for an item the declaration does not initialize.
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
        self.check_assignment_type(ctx, target, &value, rhs);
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
            ..ctx
        };
        let enclosing = self.refusals.replace(crate::body_rules::refusals(
            crate::body_rules::Body::Process,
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

    /// Lowers an instance's connections in the scope that instantiates it:
    /// each as written, whole. An element of an instance array takes its
    /// share of each once its own ports are declared
    /// ([`Self::split_array_ports`]).
    pub(super) fn instance_inputs(
        &mut self,
        ctx: Ctx,
        def: DefId,
        node: &SyntaxNode,
        instantiation: &ast::Instantiation,
        array_actual: bool,
    ) -> (Vec<Connection>, Vec<Override>) {
        let instance = ast::Instance::from_syntax(node.clone());
        // The instance of a primitive takes a delay where the others take
        // their parameter values.
        let takes_delay = self.design().def(def).kind == DefKind::Udp;
        let connections = if takes_delay {
            let array_with_actuals = instance.array().filter(|_| {
                instance
                    .connections()
                    .is_some_and(|list| list.connections().any(|connection| !connection.is_empty()))
            });
            if let Some(array) = array_with_actuals {
                self.unsupported(
                    Section::InstanceArrays,
                    self.loc(&array),
                    "terminal binding for a user-defined primitive array",
                );
                Vec::new()
            } else {
                self.primitive_terminals(ctx, node, &instance, def)
            }
        } else {
            self.connections(ctx.connection(array_actual), &instance, def)
        };
        (connections, self.overrides(ctx, instantiation, takes_delay))
    }

    /// A bare name in a connection can declare an implicit net. Literal
    /// tokens have no syntax node and lower directly to their expression.
    fn connection_expr(&mut self, ctx: Ctx, written: &ast::Expr, driven: bool) -> Option<ExprId> {
        let expr = match written.node() {
            Some(node) => {
                let expr = self.lvalue(ctx, node, true);
                if ctx.array_actual
                    && (self.calls_a_system_task(expr)
                        || !self.validate_array_actual(ctx, node, expr))
                {
                    return None;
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
        Some(expr)
    }

    /// Validate an output or inout before distributing it across an array.
    /// Single instances retain the written expression for error recovery.
    fn driven_actual(&mut self, ctx: Ctx, expr: ExprId, port_name: Option<&str>) -> Option<ExprId> {
        if self.check_writable_target(expr) {
            if self.is_lvalue(expr) {
                return Some(expr);
            }
            let text = self.design().expr_text(expr);
            let message = match port_name {
                Some(name) => format!("`{text}` cannot take the value of the port `{name}`"),
                None => format!("`{text}` cannot take the output of the gate"),
            };
            self.actual_error(expr, Code::Connection, message);
        }
        (!ctx.array_actual).then_some(expr)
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
            return self.terminals(ctx, instance);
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
    fn terminals(&mut self, ctx: Ctx, instance: &ast::Instance) -> Vec<Connection> {
        let Some(list) = instance.connections() else {
            return Vec::new();
        };
        list.connections()
            .enumerate()
            .map(|(index, connection)| {
                let node = connection.syntax();
                let expr = connection.expr().and_then(|written| {
                    let expr = self.connection_expr(ctx, &written, index == 0)?;
                    if index == 0 {
                        self.check_writable_target(expr);
                    }
                    Some(expr)
                });
                Connection {
                    port: Some(index as u32),
                    expr,
                    loc: self.loc(node),
                }
            })
            .collect()
    }

    /// The written parameter overrides (IEEE 1364-2005 §12.2): the values
    /// of the instantiation's own list, or of the bare `#value`, a number
    /// that the parser reads as a delay and that is the first ordered value
    /// of what takes none. A list nested in one of them, the `#(8)` of
    /// `.T(C#(8))` or of `.W(C#(8)::P)`, holds the values of the class it
    /// specializes (IEEE 1800-2017 §8.25) and no override of the instance.
    fn overrides(
        &mut self,
        ctx: Ctx,
        inst: &ast::Instantiation,
        takes_delay: bool,
    ) -> Vec<Override> {
        let mut overrides = Vec::new();
        let ctx = ctx.with_names(HierarchicalNames::Refused(Code::Parameter));
        for value in inst.param_values(takes_delay) {
            let loc = self.loc(&value);
            let name = value.child_text(NAME).map(str::to_owned);
            // A positional override is the expression itself; a named one
            // holds it in its parentheses, and holds nothing in empty ones.
            // A data type, an assignment pattern, a cast or a call of a
            // constant function stands in its place; the value it gives is
            // read onto the child's parameter, and no expression is lowered
            // here. What is written is a child of the node that holds it:
            // an expression below a data type, the bound of a packed
            // dimension in `.T(bit [3:0])`, is no value of the override.
            let holder = match value.child_node(ARG_LIST) {
                Some(args) => args.child_node(ARG),
                None => Some(value.clone()),
            };
            let expression = holder
                .and_then(|holder| {
                    holder
                        .child_node(DATA_TYPE)
                        .or_else(|| ast::exprs(&holder).next())
                })
                .filter(lowers_expression)
                .map(|expr| self.lower_expr(ctx, &expr));
            overrides.push(Override {
                name,
                value: expression,
                loc,
            });
        }
        overrides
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
            let expr = match matched.connection.expr() {
                Some(written) => self.connection_expr(ctx, &written, driven),
                None if matched.connection.is_named() && node.child_node(ARG_LIST).is_none() => {
                    // `.name` stands for `.name(name)`; `.name()` connects
                    // nothing.
                    let name = matched.connection.name().unwrap_or_default();
                    match self.resolve(ctx, name, self.name_loc(node)) {
                        Some(object) => Some(self.builder.add_expr(Expr {
                            kind: ExprKind::Ref(object),
                            loc,
                        })),
                        None => None,
                    }
                }
                None => None,
            };
            located[index] = Some(loc);
            found[index] = match expr {
                Some(expr) if driven => self.driven_actual(ctx, expr, Some(&ports[index].name)),
                _ => expr,
            };
        }
        if let Some(wildcard) = matched.connecting_wildcard() {
            let loc = self.loc(matched.connections[wildcard.index].connection.syntax());
            for &index in &wildcard.ports {
                let port = &ports[index];
                // A defaulted input finds no name: it keeps its default,
                // and nothing is reported (IEEE 1800 §23.3.2.4).
                let declared = self.declarations_named(ctx, &port.name).next();
                let object = match declared {
                    Some(declaration) => self.referenced_object(declaration, &port.name, loc),
                    None if port.default => None,
                    None => self.resolve(ctx, &port.name, loc),
                };
                if let Some(object) = object {
                    let expr = self.builder.add_expr(Expr {
                        kind: ExprKind::Ref(object),
                        loc,
                    });
                    found[index] = if port.direction.is_some_and(Direction::is_driven) {
                        self.driven_actual(ctx, expr, Some(&port.name))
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

    /// Bind in the child scope once its formal types include the instance's
    /// parameter values. Connection expressions already refer to parent objects.
    pub(super) fn bind_ports(&mut self, ctx: Ctx, def: DefId, ports: &[Port]) {
        for (index, port) in ports.iter().enumerate() {
            if let Some(written) = self.port_selects.get(&(def, index)).cloned() {
                match written {
                    PortExpression::Select(selects) => {
                        self.bind_selected_port(ctx, index, port, &selects);
                    }
                    PortExpression::Concatenation {
                        references,
                        bindable,
                    } => {
                        self.bind_concatenated_port(ctx, index, port, &references, bindable);
                    }
                }
            }
        }
        self.split_array_ports(ctx, def, ports);
        // Several slots can bind one formal. Publish their bindings only
        // after comparing the ultimate storage owners of all valid actuals.
        let mut owners = HashMap::new();
        let mut slots = Vec::new();
        for (index, port) in ports.iter().enumerate() {
            if self.port_selects.contains_key(&(def, index)) {
                continue;
            }
            if port.direction != Some(Direction::Ref) || port.object_name().is_empty() {
                continue;
            }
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
                if formal.kind != ObjKind::Var || expected.is_error() || supplied.is_error() {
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
        element: Option<super::plan::ArrayElement>,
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
        let outputs = kind.outputs().0;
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
            let driven = match kind {
                GateKind::Buf | GateKind::Not => index + 1 < count,
                GateKind::Pullup | GateKind::Pulldown => true,
                GateKind::Tran
                | GateKind::Tranif0
                | GateKind::Tranif1
                | GateKind::Rtran
                | GateKind::Rtranif0
                | GateKind::Rtranif1 => index < 2,
                _ => index < outputs,
            };
            terminals.push(Connection {
                port: Some(index as u32),
                expr: self.gate_terminal_expr(ctx, kind, connection, loc, driven),
                loc,
            });
        }
        let terminals = self.gate_terminals(terminals, element);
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
            params: Vec::new(),
            time_scale: None,
            loc,
        });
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
                self.driven_actual(ctx, expr, None)
            } else {
                Some(expr)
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

    /// The terminals of one gate of a gate array: each takes its share of
    /// the terminal as written. A terminal of another width is an error of
    /// the design, and the gate takes none of it.
    fn gate_terminals(
        &mut self,
        terminals: Vec<Connection>,
        element: Option<super::plan::ArrayElement>,
    ) -> Vec<Connection> {
        let Some(element) = element else {
            return terminals;
        };
        terminals
            .into_iter()
            .map(|terminal| {
                let Some(actual) = terminal.expr else {
                    return terminal;
                };
                let loc = terminal.loc;
                let share = self.array_share(actual, 1, element, loc);
                match share {
                    array::Share::Whole => terminal,
                    array::Share::Part(part) => Connection {
                        expr: Some(part),
                        ..terminal
                    },
                    array::Share::Unconnected => Connection {
                        expr: None,
                        ..terminal
                    },
                    array::Share::Mismatch(found) => {
                        let text = self.design().expr_text(actual);
                        self.error(
                            Code::Connection,
                            loc,
                            format!(
                                "a terminal of a gate array of {} gates takes `1` bit, to each gate, or `{}` bits, split between them, and `{text}` has {found}",
                                element.count,
                                whole(1, element),
                            ),
                        );
                        Connection {
                            expr: None,
                            ..terminal
                        }
                    }
                }
            })
            .collect()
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

/// Whether the expression a parameter override writes is lowered into
/// `Override::value`. A data type at the top, an assignment pattern below
/// it, or a cast or a call of a function of the design, at the top or below
/// it, stands in its place: the hierarchy pass reads the value it gives
/// onto the parameter it overrides. The walk goes below a system call,
/// whose arguments can call a function of the design.
fn lowers_expression(written: &SyntaxNode) -> bool {
    if written.kind() == DATA_TYPE {
        return false;
    }
    let cast_or_call = |node: &SyntaxNode| match node.kind() {
        CAST_EXPR => true,
        CALL => ast::Call::from_syntax(node.clone())
            .callee()
            .is_some_and(|callee| !callee.is_system()),
        _ => false,
    };
    !cast_or_call(written)
        && !written
            .descendants()
            .any(|node| node.kind() == ASSIGN_PATTERN || cast_or_call(&node))
}
