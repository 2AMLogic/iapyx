//! Declarations: the objects a scope declares, and their types.
//!
//! A declaration is read as a view of the object it names: a net of a type
//! or a variable, the type, and whether a range was given. A port of a
//! header that lists names (IEEE 1364-2005 §12.3.3) is declared twice,
//! once by its direction and once by its net or variable declaration, and
//! the two views have to agree; a port of a header that declares its ports
//! has one view.

use std::collections::HashSet;

use iapyx_syntax::ast::{self, AstNode, ModuleDecl, UnpackedDimension};
use iapyx_syntax::SyntaxElement::{Node, Token};
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::{SyntaxNode, TextRange};

use super::plan::param::{Expressions, Read};
use super::plan::{param, Value};
use super::select::SelectSite;
use super::{
    concatenation_called, direction_of, element_of, header_port, interface_port, Ctx, DefId,
    Elaborator, HeaderPort, LexicalDeclaration, PortExpression, PortReference,
};
use crate::design::{
    Code, Const, Design, Diagnostic, Dim, Direction, Element, Expr, ExprId, ExprKind, Loc,
    NetProps, NetType, ObjKind, Object, ObjectId, ParameterOrigin, Port, ScopeKind, Section,
    Severity, SubroutineKind, Type, TypeId,
};
use crate::typing::data_type::{ArrayDimension, DataType};
use crate::typing::scope::{identifier_key, DelayCorner};
use crate::typing::TYPE_OPERATOR_RANGE;
use iapyx_value::Sign;

/// What one declaration says about the object it names.
#[derive(Clone, Debug)]
pub(crate) struct View {
    /// `None` for a variable, `Some` for a net of that type.
    pub net: Option<NetType>,
    pub ty: TypeId,
    /// Whether the declaration gave a packed range.
    pub ranged: bool,
    /// Whether the declaration said `signed` or `unsigned`, and which.
    pub signing: Option<bool>,
    /// Whether the declaration said `reg`.
    pub reg: bool,
    /// Whether the declaration named a net type.
    pub net_named: bool,
    /// Whether the declaration named a data type, `int`, `logic`, a struct
    /// or a type name, rather than a range or signing alone.
    pub typed: bool,
    /// A net's strength, charge and delay.
    pub props: Option<NetProps>,
    pub loc: Loc,
}

/// What the tokens of a declaration say before its names.
#[derive(Debug, Default)]
pub(super) struct Scan {
    element: Option<Element>,
    /// An explicit variable kind, or a Verilog-2005 `reg` port.
    variable: bool,
    reg: bool,
    net: Option<NetType>,
    signing: Option<bool>,
    /// A struct, an enum, a union, a chandle, or a type named by an
    /// identifier.
    complex: bool,
    /// The data type the declaration names with one identifier, when it
    /// does: a type parameter of the scope, or a type not resolved yet.
    type_name: Option<SyntaxNode>,
    /// The data type the declaration writes with the type operator,
    /// `var type(a) v`, when it does.
    type_expr: Option<ast::DataType>,
    /// `const`, `rand`, `randc`, `static` or `automatic`.
    qualifiers: Vec<&'static str>,
}

impl Scan {
    /// A type reference is explicit even when a formal's type has to be
    /// read in the scope of the subroutine body.
    fn explicit_type(&self) -> bool {
        self.element.is_some() || self.complex || self.type_expr.is_some()
    }

    /// The typing layer can read a type reference in the body scope. It
    /// rejects a packed dimension after the operator only for a constant
    /// call, so elaboration reads such a type itself to report it for any.
    pub(super) fn takes_type_from_typing(&self) -> bool {
        !self.complex
            && self.qualifiers.is_empty()
            && self
                .type_expr
                .as_ref()
                .is_none_or(|ty| ty.packed_dimensions().next().is_none())
    }

    /// Drops the `const` of a `const ref` argument, a part of its direction
    /// and no qualifier of a variable (IEEE 1800 §13.5.2).
    pub(super) fn read_const_as_direction(&mut self) {
        self.qualifiers.retain(|qualifier| *qualifier != "const");
    }
}

impl Elaborator<'_> {
    /// Declares what a module's header declares: its parameters and, for
    /// a header of port declarations, its ports. A port that inherits the
    /// direction of the declaration before it, the `b` of `input a, b`,
    /// inherits its whole declaration (IEEE 1364-2005 §12.3.3).
    pub(crate) fn declare_header(&mut self, ctx: Ctx, module: &ModuleDecl) {
        let Some(header) = module.header() else {
            return;
        };
        let Some(list) = header.ports() else {
            return;
        };
        let nodes: Vec<SyntaxNode> = list.ports().collect();
        // A header of port declarations may list several names for one
        // declaration. Read as Verilog-2005, the parser gives the second
        // name a node of its own.
        let ansi = nodes.iter().any(|node| node.kind() == PORT_DECL);
        let mut direction = Some(Direction::Inout);
        let mut inherited: Option<View> = None;
        let mut connected_ports = None;
        for node in nodes {
            match node.kind() {
                PORT_DECL => {}
                PORT if ansi => {
                    // A port that is not a plain name is reported by
                    // `header_ports` and declares nothing here.
                    let Some(path) = node
                        .child_node(PATH_EXPR)
                        .filter(|_| header_port(&node) == HeaderPort::Name)
                    else {
                        continue;
                    };
                    let view = inherited.clone().unwrap_or_else(|| View {
                        net: Some(NetType::Wire),
                        ty: self.scalar(Element::Logic),
                        ranged: false,
                        signing: None,
                        reg: false,
                        net_named: false,
                        typed: false,
                        props: None,
                        loc: self.loc(&path),
                    });
                    let loc = self.loc(&path);
                    let name = path.child_text(PATH_NAME).unwrap_or_default();
                    let object = self.port_object(ctx, name, loc, direction, Some(&view), None);
                    self.declare(object);
                    continue;
                }
                // A port of a header that lists names, a concatenation of
                // references included, declares nothing here:
                // `finish_ports` declares its objects from the declarations
                // of the body.
                PORT => continue,
                _ => continue,
            }
            let decl = ast::PortDecl::from_syntax(node.clone());
            // An interface port names the interface before its own name
            // (IEEE 1800 clause 25); elaboration reports it.
            if interface_port(&decl) {
                let loc = self.loc(&node);
                self.unsupported(Section::Interfaces, loc, "an interface port");
                continue;
            }
            direction = decl.direction().and_then(direction_of).or(direction);
            // An explicit .name(expr) has no declarator here, but starts a
            // fresh declaration for any bare port that follows it.
            let view = if decl.inherits_type() {
                inherited
                    .clone()
                    .unwrap_or_else(|| self.port_view(ctx, &node, direction))
            } else {
                self.port_view(ctx, &node, direction)
            };
            inherited = Some(view.clone());
            for item in decl.names() {
                let Some(name) = item.name() else {
                    continue;
                };
                let loc = self.name_loc(item.syntax());
                let view = self.with_unpacked(ctx, &view, item.syntax());
                let object = self.port_object(ctx, name, loc, direction, Some(&view), None);
                self.declare(object);
            }
            // An initializer in the header, `output reg q = 1`, runs like
            // one in the body (IEEE 1364-2005 §12.3.3). An input's default
            // is the value the port takes in an instance that leaves it
            // unconnected (IEEE 1800 §23.2.2.4).
            if direction == Some(Direction::Input) {
                self.input_port_defaults(ctx, &decl, view.net.is_none(), &mut connected_ports);
                continue;
            }
            self.declaration_assignments(ctx, &node, view.net.is_none());
        }
    }

    /// Every declared input default must be a constant expression, even in an
    /// instance that supplies an actual. Only an unconnected port gets a driver.
    fn input_port_defaults(
        &mut self,
        ctx: Ctx,
        decl: &ast::PortDecl,
        variable: bool,
        connected_ports: &mut Option<HashSet<Loc>>,
    ) {
        for item in decl.names() {
            let Some(value) = item.value() else { continue };
            match self.declaration_constant(ctx, &value, ConstantSite::InputDefault) {
                Value::Error => continue,
                Value::Type(_) => {
                    self.error(
                        Code::Port,
                        self.loc(&value),
                        "an input port default requires a value expression".to_owned(),
                    );
                    continue;
                }
                _ => {}
            }
            // Binding has already placed actuals in formal-port order. Index
            // the connected declarations once, only if a default needs it.
            let connected = connected_ports.get_or_insert_with(|| {
                let design = self.design();
                let instance = design.instance(ctx.instance);
                instance
                    .connections
                    .iter()
                    .zip(&design.def(instance.def).ports)
                    .filter(|(connection, _)| connection.expr.is_some())
                    .map(|(_, port)| port.loc)
                    .collect()
            });
            if !connected.contains(&self.name_loc(item.syntax())) {
                self.declaration_assignment(ctx, item.syntax(), &value, variable);
            }
        }
    }

    /// Declares the nets of a net declaration.
    pub(crate) fn declare_net(&mut self, ctx: Ctx, def: Option<DefId>, node: &SyntaxNode) {
        let decl = ast::NetDecl::from_syntax(node.clone());
        let Some(net) = decl.net_type().and_then(NetType::parse) else {
            return;
        };
        let scan = self.scan(node);
        let view = self.view(ctx, node, &scan, Some(net));
        let props = self.net_props(ctx, node);
        // `vectored` and `scalared` stand only in a declaration with a range
        // (IEEE 1364-2005 §4.2.1, Syntax 4-1; IEEE 1800-2023 §6.7, Syntax
        // 6-2 note 16). A type parameter can supply the packed dimension.
        if let Some(kind) = node.child_node(VECTOR_KIND) {
            let ty = self.design().r#type(view.ty);
            if !ty.is_error() && ty.packed.is_empty() {
                let keyword = kind.first_token_text().unwrap_or_default();
                self.error(
                    Code::Syntax,
                    self.loc(&kind),
                    format!(
                        "`{keyword}` needs a range: a net declared `{keyword}` has at least one \
                         packed dimension (IEEE 1364-2005 §4.2.1; IEEE 1800-2023 §6.7)"
                    ),
                );
            }
        }
        for item in decl.names() {
            let Some(name) = item.name() else {
                continue;
            };
            let loc = self.name_loc(item.syntax());
            let named = self.with_unpacked(ctx, &view, item.syntax());
            let view = View {
                loc,
                props: props.clone(),
                ..named
            };
            self.declare_or_defer(ctx, def, name, ObjKind::Net(net), view, false);
        }
    }

    /// Declares the variables of a `reg`, `integer`, `real`, `time` or
    /// `realtime` declaration (IEEE 1364-2005 clause 3; IEEE 1800 §6.3).
    pub(crate) fn declare_var(
        &mut self,
        ctx: Ctx,
        def: Option<DefId>,
        node: &SyntaxNode,
        automatic: bool,
    ) {
        let decl = ast::VarDecl::from_syntax(node.clone());
        let scan = self.scan(node);
        let view = self.variable_view(ctx, node, &scan);
        for item in decl.names() {
            let Some(name) = item.name() else {
                continue;
            };
            let loc = self.name_loc(item.syntax());
            let view = self.with_unpacked(ctx, &view, item.syntax());
            let view = View { loc, ..view };
            self.declare_or_defer(ctx, def, name, ObjKind::Var, view, automatic);
        }
    }

    /// Declares the events of an `event` declaration.
    pub(crate) fn declare_event(
        &mut self,
        ctx: Ctx,
        def: Option<DefId>,
        node: &SyntaxNode,
        automatic: bool,
    ) {
        let scalar = self.scalar(Element::Event);
        for item in node.child_nodes(DECL_ITEM) {
            let Some(name) = item.child_text(NAME) else {
                continue;
            };
            let loc = self.name_loc(&item);
            let view = View {
                net: None,
                ty: scalar,
                ranged: false,
                signing: None,
                reg: false,
                net_named: false,
                typed: false,
                props: None,
                loc,
            };
            let view = self.with_unpacked(ctx, &view, &item);
            self.declare_or_defer(ctx, def, name, ObjKind::Event, view, automatic);
            if let Some(initializer) = ast::exprs(&item).next() {
                self.unsupported(
                    Section::Variables,
                    self.loc(&initializer),
                    "an event declaration initializer",
                );
            }
        }
    }

    /// Declares the parameters and the localparams of a declaration inside
    /// a block in the scope of the block (IEEE 1364-2005 §9.8.1; IEEE 1800
    /// §9.8.1, §6.20.1, §6.20.2). Each value is a constant expression read
    /// in the scope of the block, once per instance: a parameter of an
    /// enclosing block, of a generate block or of the instance gives a
    /// name, and a variable of the block does not. The type is the one the
    /// declaration writes, or the one of the value. A name of the block
    /// hides a parameter of an enclosing scope and is no name after the
    /// block. No instance override reaches a parameter of a block: it takes
    /// the value its declaration gives.
    pub(crate) fn declare_block_parameters(&mut self, ctx: Ctx, node: &SyntaxNode) {
        let decl = ast::ParamDecl::from_syntax(node.clone());
        let module = self
            .design()
            .def(self.design().instance(ctx.instance).def)
            .name
            .clone();
        for declared in param::collect(&decl, false) {
            let name = declared.name.clone();
            let loc = self.name_loc(&declared.decl);
            let default = declared.default.as_ref().map(|node| self.loc(node));
            let mut read = || {
                let mut constants = RangeConstants {
                    elaborator: self,
                    ctx,
                    at: loc,
                    site: ConstantSite::BlockParameter,
                    defining: Some(name.clone()),
                };
                let ty = param::resolve_param_type(&mut constants, &declared.ty, &declared.decl);
                let (value, inferred) = match &declared.default {
                    Some(default) => {
                        param::evaluate(&mut constants, default, &ty, (&name, &module))
                    }
                    // A declaration without a value is a syntax error the
                    // parser reports.
                    None => (Value::Error, None),
                };
                (value, ty.with_value(inferred))
            };
            let (value, ty) = read();
            self.declare_parameter(
                Object {
                    name,
                    scope: ctx.scope,
                    ty: 0.into(),
                    kind: ObjKind::Param {
                        local: declared.local,
                        default,
                        value: None,
                        origin: ParameterOrigin::Default,
                        value_loc: default,
                    },
                    port: None,
                    implicit: false,
                    automatic: false,
                    net: None,
                    loc,
                },
                &value,
                &ty,
            );
        }
    }

    /// Remembers what an `input`, `output` or `inout` declaration of the
    /// body says about its ports.
    pub(crate) fn record_port(&mut self, ctx: Ctx, def: DefId, node: &SyntaxNode) {
        let decl = ast::PortDecl::from_syntax(node.clone());
        let view = self.port_view(ctx, node, decl.direction().and_then(direction_of));
        for item in decl.names() {
            let Some(name) = item.name() else {
                continue;
            };
            let loc = self.name_loc(item.syntax());
            let key = (ctx.instance, identifier_key(name).to_owned());
            if !self.is_port(def, name) {
                self.error(
                    Code::Port,
                    loc,
                    format!("`{name}` is not in the port list of the module"),
                );
            } else if let Some(previous) =
                self.port_views.get(&key).map(|view| view.loc).or_else(|| {
                    // An ordinary ANSI declaration already declared its object
                    // in the header, before any body declarations were read.
                    let id = self.design().lookup(ctx.scope, name)?;
                    let declared = self.design().object(id);
                    declared.port.map(|_| declared.loc)
                })
            {
                self.report(
                    Diagnostic::error(
                        Code::Duplicate,
                        loc,
                        format!("`{name}` is declared twice as a port"),
                    )
                    .with_note(previous, "it was declared here".to_owned()),
                );
            } else {
                let named = self.with_unpacked(ctx, &view, item.syntax());
                self.port_views.insert(key, View { loc, ..named });
            }
        }
    }

    /// Declares the ports of a header that lists names, from the views
    /// their declarations gave, and reports a port nothing declares.
    pub(crate) fn finish_ports(&mut self, ctx: Ctx, def: DefId) {
        let ports: Vec<Port> = self.design().def(def).ports.clone();
        for (index, port) in ports.iter().enumerate() {
            if self.explicit_ports.contains(&port.loc) {
                continue;
            }
            if let Some(PortExpression::Concatenation { references, .. }) =
                self.port_selects.get(&(def, index)).cloned()
            {
                let called = concatenation_called(port);
                for (name, reference) in port.members.iter().zip(references) {
                    let undirected = format!(
                        "the port reference `{name}` of the concatenation port `{called}` has no input, output or inout declaration"
                    );
                    self.finish_port_object(
                        ctx,
                        name,
                        self.loc(&reference.path),
                        reference.direction,
                        &undirected,
                    );
                }
                continue;
            }
            // A port a non-ANSI header names apart from its object binds
            // that object (IEEE 1364-2005 §12.3.2).
            let name = port.object_name();
            if name.is_empty() {
                continue;
            }
            // A port bound to a select has no name of its own.
            let called = if port.name.is_empty() {
                name
            } else {
                port.name.as_str()
            };
            let undirected =
                format!("the port `{called}` has no input, output or inout declaration");
            self.finish_port_object(ctx, name, port.loc, port.direction, &undirected);
        }
        self.bind_ports(ctx, def, &ports);
        self.builder.sort_scope(ctx.scope);
    }

    /// Bind one slot in this instance. Publish its directions only after
    /// all references and selects have been checked. A rejected alias
    /// must neither contribute a direction nor invalidate another slot.
    pub(super) fn bind_header_port(
        &mut self,
        ctx: Ctx,
        index: usize,
        port: &Port,
        written: Option<&PortExpression>,
    ) -> Option<()> {
        let explicit = port
            .direction
            .filter(|_| self.explicit_ports.contains(&port.loc));
        match written {
            Some(PortExpression::Concatenation {
                references,
                bindable,
            }) => {
                let expression =
                    self.concatenated_port(ctx, port, references, *bindable, explicit)?;
                self.builder
                    .bind_port_select(ctx.instance, index, Some(expression));
            }
            Some(PortExpression::Empty) if explicit == Some(Direction::Ref) => {
                self.unsupported(
                    Section::Ports,
                    port.loc,
                    &format!(
                        "the ref port `.{}()` without a variable to alias",
                        port.name
                    ),
                );
                return None;
            }
            Some(PortExpression::Empty) => {}
            _ => {
                let name = port.object_name();
                if explicit.is_none() && written.is_none() {
                    return Some(());
                }
                if name.is_empty() {
                    // An unread expression was reported at the header.
                    return None;
                }
                let object = self.header_port_object(ctx, port, name, explicit)?;
                if let Some(PortExpression::Select(selects)) = written {
                    let expression = self.selected_port(ctx, port, object, selects)?;
                    self.builder
                        .bind_port_select(ctx.instance, index, Some(expression));
                }
                if let Some(direction) = explicit {
                    self.builder.add_port_direction(object, direction);
                }
            }
        }
        Some(())
    }

    /// Resolve a reference and check an explicit ANSI port's direction
    /// (IEEE 1800 §23.2.2.2, §23.3.3). A direction can be wrong for this
    /// port without invalidating the object for any other port.
    fn header_port_object(
        &mut self,
        ctx: Ctx,
        port: &Port,
        name: &str,
        explicit: Option<Direction>,
    ) -> Option<ObjectId> {
        let object = self.design().lookup(ctx.scope, name);
        let Some(direction) = explicit else {
            return object;
        };
        let Some(id) = object else {
            let kind = self
                .non_value(ctx.scope, name)
                .map(|kind| (ctx.scope, LexicalDeclaration::NonValue(kind)));
            return self.missing_object(ctx, name, port.loc, kind);
        };
        let called = &port.name;
        let kind = &self.design().object(id).kind;
        let message = match (kind, direction) {
            (_, Direction::Inout) if kind.is_variable() => {
                format!("the inout port `{called}` must bind a net, and `{name}` is a variable")
            }
            (ObjKind::Net(_), Direction::Ref) => {
                format!("the ref port `{called}` must bind a variable, and `{name}` is a net")
            }
            _ if kind.is_variable() || matches!(kind, ObjKind::Net(_)) => return Some(id),
            _ => format!("the port `{called}` binds `{name}`, which is no net and no variable"),
        };
        self.error(Code::Port, port.loc, message);
        None
    }

    /// Declares the object a port of a header that lists names binds,
    /// `name`, from the views of its declarations and the direction of the
    /// port, or reports a port nothing gives a direction with `undirected`.
    fn finish_port_object(
        &mut self,
        ctx: Ctx,
        name: &str,
        loc: Loc,
        direction: Option<Direction>,
        undirected: &str,
    ) {
        if let Some(id) = self.design().lookup(ctx.scope, name) {
            let object = self.design().object(id);
            if object.port.is_some() {
                return;
            }
            if direction.is_some() || matches!(object.kind, ObjKind::Specparam { .. }) {
                self.duplicate_object(name, object.loc, loc);
                return;
            }
        }
        let key = (ctx.instance, identifier_key(name).to_owned());
        let view = self.port_views.remove(&key);
        let data = self.port_data.remove(&key);
        let Some(direction) = direction else {
            let loc = data.as_ref().map_or(loc, |data| data.loc);
            self.error(Code::Port, loc, undirected.to_owned());
            if let Some(data) = data {
                let kind = data.net.map_or(ObjKind::Var, ObjKind::Net);
                self.declare(Object {
                    name: name.to_owned(),
                    scope: ctx.scope,
                    kind,
                    ty: data.ty,
                    port: None,
                    implicit: false,
                    automatic: false,
                    net: data.props.clone(),
                    loc,
                });
            }
            return;
        };
        let object = self.port_object(ctx, name, loc, Some(direction), view.as_ref(), data);
        self.declare(object);
    }

    /// Gives the instance the concatenation its port binds, `.CX({b, c})`
    /// or `{b, c[1]}` (IEEE 1364-2005 §12.3.2): each reference as an
    /// lvalue in the scope of the instance, a select of it as
    /// [`Self::selected_port`] reads one. The port binds nothing when
    /// a select of a reference is reported. A concatenation in a `ref`
    /// port is reported as a select in one is, and leaves the connection
    /// unbound.
    fn concatenated_port(
        &mut self,
        ctx: Ctx,
        port: &Port,
        references: &[PortReference],
        bindable: bool,
        explicit: Option<Direction>,
    ) -> Option<ExprId> {
        if bindable && port.direction == Some(Direction::Ref) {
            self.unsupported(
                Section::Ports,
                port.loc,
                "a concatenation in a ref port of the header",
            );
            return None;
        }
        let mut objects = Vec::new();
        let mut parts = Vec::with_capacity(references.len());
        let mut complete = bindable;
        for (name, reference) in port.members.iter().zip(references) {
            let path = &reference.path;
            let key = (ctx.instance, identifier_key(name).to_owned());
            // A member binds only as the object of a port this instance
            // declared; a parameter or a conflicting declaration is not.
            let object = self
                .header_port_object(ctx, port, name, explicit)
                .filter(|&id| {
                    let object = self.design().object(id);
                    (explicit.is_some() || object.port.is_some())
                        && !self.design().r#type(object.ty).is_error()
                })
                .filter(|_| !self.port_conflicts.contains(&key));
            let Some(object) = object else {
                complete = false;
                continue;
            };
            if explicit.is_some() {
                objects.push(object);
            }
            let loc = self.loc(path);
            let written = path.child_nodes(SELECT).collect::<Vec<_>>();
            if written.is_empty() {
                if let Some(message) = self.object_type(object).packed_concat_operand_error() {
                    self.error(Code::Port, loc, message);
                    complete = false;
                    continue;
                }
                parts.push(self.builder.add_expr(Expr {
                    kind: ExprKind::Ref(object),
                    loc,
                }));
                continue;
            }
            if explicit.is_some() && self.selects_beyond_reference(object, &written) {
                self.unread_port_expression(port);
                return None;
            }
            // Every select is read, so each bad one is reported.
            match self.port_select(ctx, name, object, &written, loc) {
                Some(select) => parts.push(select),
                None => complete = false,
            }
        }
        if !complete {
            return None;
        }
        if let Some(direction) = explicit {
            for object in objects {
                self.builder.add_port_direction(object, direction);
            }
        }
        Some(self.builder.add_expr(Expr {
            kind: ExprKind::Concat(parts.into_boxed_slice()),
            loc: port.loc,
        }))
    }

    /// Binds the selected part after the instance has declared the whole object.
    fn selected_port(
        &mut self,
        ctx: Ctx,
        port: &Port,
        object: ObjectId,
        selects: &[SyntaxNode],
    ) -> Option<ExprId> {
        let name = port.object_name();
        let explicit = self.explicit_ports.contains(&port.loc);
        if port.direction == Some(Direction::Ref) {
            self.unsupported(
                Section::Ports,
                port.loc,
                &format!("a select of `{name}` in a ref port of the header"),
            );
            return None;
        } else if explicit && self.selects_beyond_reference(object, selects) {
            self.unread_port_expression(port);
            return None;
        }
        self.port_select(ctx, name, object, selects, port.loc)
    }

    fn unread_port_expression(&mut self, port: &Port) {
        self.unsupported(
            Section::Ports,
            port.loc,
            &format!("the port `.{}` bound to an expression", port.name),
        );
    }

    /// Whether the select of an explicit port of an ANSI-style header is
    /// one a port reference has no form for: of an element of an array, of a
    /// select, or an indexed one. The parentheses there take an expression
    /// (IEEE 1800 §23.2.2.2, A.1.3), so each is unread and no error.
    fn selects_beyond_reference(&self, object: ObjectId, selects: &[SyntaxNode]) -> bool {
        let ty = self.design().r#type(self.design().object(object).ty);
        !ty.unpacked.is_empty()
            || selects.len() > 1
            || selects.iter().any(|select| {
                select
                    .children_with_tokens()
                    .any(|part| matches!(part.kind(), PLUS_COLON | DASH_COLON))
            })
    }

    /// The part of `object` a select in a header binds its port
    /// to, `bus[1]` or `bus[3:0]` (IEEE 1364-2005 §12.3.2), as an lvalue in
    /// the scope of the instance. The index or the bounds are constant
    /// expressions the instance reads; they shall be known integers within
    /// the range the declaration gives the object, and a part select shall
    /// run as that range does, as Icarus Verilog refuses each. `None` when
    /// the select is reported.
    fn port_select(
        &mut self,
        ctx: Ctx,
        name: &str,
        object: ObjectId,
        selects: &[SyntaxNode],
        loc: Loc,
    ) -> Option<ExprId> {
        const PORT: SelectSite = SelectSite {
            site: ConstantSite::PortSelect,
            terminal: "port",
            owner: "the header",
        };
        let ty = self.design().object(object).ty;
        let ty = self.design().r#type(ty).clone();
        let [select] = selects else {
            self.error(
                Code::Port,
                self.loc(&selects[1]),
                format!("a second select in the port of the header for `{name}`: a port reference takes one"),
            );
            return None;
        };
        let select_loc = self.loc(select);
        if ty.unpacked.is_empty() && self.is_vectored_net(object) {
            self.refuse_vectored_select(name, select_loc);
            return None;
        }
        if select
            .children_with_tokens()
            .any(|part| matches!(part.kind(), PLUS_COLON | DASH_COLON))
        {
            self.error(
                Code::Port,
                select_loc,
                format!(
                    "an indexed part select in the port of the header for `{name}`: a port reference takes a bit select or a part select"
                ),
            );
            return None;
        }
        if ty.is_error() {
            return None;
        }
        if !ty.unpacked.is_empty() {
            self.error(
                Code::Port,
                select_loc,
                format!(
                    "the port of the header selects an element of the array `{name}`: a port reference selects a bit or a part of a vector"
                ),
            );
            return None;
        }
        let Some(range) = ty.select_range() else {
            self.error(
                Code::Port,
                select_loc,
                format!(
                    "the port of the header selects a bit of `{name}`, which its declaration gives no range"
                ),
            );
            return None;
        };
        let (kind, first, last) = self.constant_select(ctx, name, select, range, PORT)?;
        // An index can select a whole row of a packed array. Retain its
        // type just as for a select in the actual of an instance array.
        let slice = matches!(kind, crate::design::Select::Part { .. })
            .then(|| crate::typing::Range::new(first.into(), last.into()));
        let Some(selected) = crate::typing::packed_select_type(&self.object_type(object), slice)
        else {
            self.unsupported(
                Section::Ports,
                select_loc,
                "a port select too wide to elaborate",
            );
            return None;
        };
        let base = self.builder.add_expr(Expr {
            kind: ExprKind::Ref(object),
            loc,
        });
        let expr = self.builder.add_expr(Expr {
            kind: ExprKind::Select { base, select: kind },
            loc,
        });
        self.array_types.insert(expr, selected);
        Some(expr)
    }

    /// Declares what a net, variable or event declaration names, or keeps
    /// its view for a port of a header that lists names (IEEE 1364-2005
    /// §12.3.3): the data of a port nothing declares yet waits for
    /// [`Self::finish_ports`], which declares it with its direction.
    fn declare_or_defer(
        &mut self,
        ctx: Ctx,
        def: Option<DefId>,
        name: &str,
        kind: ObjKind,
        view: View,
        automatic: bool,
    ) {
        if def.is_some_and(|def| self.is_port(def, name)) && self.lookup(ctx, name).is_none() {
            let key = (ctx.instance, identifier_key(name).to_owned());
            if let Some(first) = self.port_data.get(&key).map(|first| first.loc) {
                // The first declaration stays; the port binds nothing.
                self.duplicate_object(name, view.loc, first);
                self.port_conflicts.insert(key);
            } else {
                self.port_data.insert(key, view);
            }
        } else {
            self.declare(Object {
                name: name.to_owned(),
                scope: ctx.scope,
                kind,
                ty: view.ty,
                port: None,
                implicit: false,
                automatic,
                net: view.props,
                loc: view.loc,
            });
        }
    }

    /// The object of a port, from the view of its direction's declaration
    /// and, for a header that lists names, the view of its net or variable
    /// declaration. Two views have to agree.
    fn port_object(
        &mut self,
        ctx: Ctx,
        name: &str,
        loc: Loc,
        direction: Option<Direction>,
        view: Option<&View>,
        data: Option<View>,
    ) -> Object {
        let keyword = direction.map_or("port", Direction::name);
        let reg = view
            .map(|view| view.reg)
            .or_else(|| data.as_ref().map(|data| data.reg));
        let had_net_declaration = data.as_ref().is_some_and(|data| data.net.is_some());
        let (net, ty, props) = match (view, data) {
            (None, Some(data)) => (data.net, data.ty, data.props),
            (Some(view), None) => (view.net, view.ty, view.props.clone()),
            (Some(view), Some(data))
                if (view.typed && view.net.is_some() && data.net.is_some())
                    || ((view.net_named || view.net.is_none()) && view.net == data.net) =>
            {
                // An explicitly typed net port already declares its object,
                // even if another declaration specifies a different net kind.
                // Keep the first declaration for recovery.
                let (first, second) = if view.loc < data.loc {
                    (view, &data)
                } else {
                    (&data, view)
                };
                self.duplicate_object(name, second.loc, first.loc);
                self.port_conflicts
                    .insert((ctx.instance, identifier_key(name).to_owned()));
                (first.net, first.ty, first.props.clone())
            }
            (Some(view), Some(data)) => {
                self.check_port_net(ctx, name, keyword, view, &data);
                let ty = self.agreeing_type(ctx, name, keyword, view, &data);
                (data.net, ty, data.props.or_else(|| view.props.clone()))
            }
            (None, None) => (Some(NetType::Wire), self.scalar(Element::Logic), None),
        };
        if net.is_some()
            && !had_net_declaration
            && view.is_some_and(|view| {
                !view.net_named && self.default_nettype_at(view.loc.start).is_none()
            })
        {
            self.port_declaration_error(
                ctx,
                name,
                loc,
                format!("the port `{name}` requires a net type under `default_nettype none`"),
            );
        }
        if net.is_none() && direction == Some(Direction::Inout) {
            self.port_declaration_error(
                ctx,
                name,
                loc,
                format!("the inout port `{name}` must be a net"),
            );
        }
        if net.is_some() && direction == Some(Direction::Ref) {
            self.port_declaration_error(
                ctx,
                name,
                loc,
                format!("the ref port `{name}` must be a variable"),
            );
        }
        if reg == Some(true) && direction == Some(Direction::Input) {
            self.port_declaration_error(
                ctx,
                name,
                loc,
                format!("the input port `{name}` is declared as a `reg`"),
            );
        }
        Object {
            name: name.to_owned(),
            scope: ctx.scope,
            kind: net.map_or(ObjKind::Var, ObjKind::Net),
            ty,
            port: direction,
            implicit: false,
            automatic: false,
            net: props,
            loc,
        }
    }

    /// Retain the member for name lookup, but prevent concatenation ports
    /// from binding it in this instance, even if the diagnostic was already
    /// reported for another instance.
    fn port_declaration_error(&mut self, ctx: Ctx, name: &str, loc: Loc, message: String) {
        self.port_conflicts
            .insert((ctx.instance, identifier_key(name).to_owned()));
        self.error(Code::Port, loc, message);
    }

    /// Only an output with an implicit net kind can take its variable
    /// kind from a separate declaration (IEEE 1364-2005 §12.3.3).
    fn check_port_net(&mut self, ctx: Ctx, name: &str, keyword: &str, view: &View, data: &View) {
        let message = match (view.net, data.net) {
            (Some(_), None) if keyword != "output" || view.net_named => {
                format!("the {keyword} port `{name}` is also declared as a variable")
            }
            (None, Some(_)) => format!("the {keyword} port `{name}` is also declared as a net"),
            (Some(port_net), Some(data_net)) if view.net_named && port_net != data_net => {
                format!(
                    "the port `{name}` is declared as a `{}` net and as a `{}` net",
                    port_net.name(),
                    data_net.name()
                )
            }
            _ => return,
        };
        self.port_declaration_error(ctx, name, data.loc, message);
    }

    /// The type two views agree on: a range in one declaration and not in
    /// the other is a disagreement, as are two different ranges.
    fn agreeing_type(
        &mut self,
        ctx: Ctx,
        name: &str,
        keyword: &str,
        view: &View,
        data: &View,
    ) -> TypeId {
        let port_ty = self.design().r#type(view.ty);
        let data_ty = self.design().r#type(data.ty);
        if port_ty.is_error() {
            return view.ty;
        }
        if data_ty.is_error() {
            return data.ty;
        }
        let other = format!("its {keyword} declaration");
        let report = |this: &mut Self, message: String| {
            this.port_declaration_error(ctx, name, data.loc, message)
        };
        match (view.ranged, data.ranged) {
            (true, false) => report(
                self,
                format!(
                    "the port `{name}` has a range in {other} and none in its net or variable declaration"
                ),
            ),
            (false, true) => report(
                self,
                format!(
                    "the port `{name}` has a range in its net or variable declaration and none in {other}"
                ),
            ),
            (true, true) if port_ty.packed != data_ty.packed => {
                report(
                    self,
                    format!("the port `{name}` is declared as `{port_ty}` and as `{data_ty}`"),
                );
            }
            _ => {}
        }
        if view.signing.is_some() && data.signing.is_some() && view.signing != data.signing {
            report(
                self,
                format!("the port `{name}` is signed in one declaration and unsigned in the other"),
            );
        }
        if data.ranged || !view.ranged {
            data.ty
        } else {
            view.ty
        }
    }

    /// Apply the port-kind defaults of IEEE 1800 §23.2.2.3. An explicit
    /// data type implies a variable only for an output port.
    pub(crate) fn port_view(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        direction: Option<Direction>,
    ) -> View {
        let scan = self.scan(node);
        let variable = scan.variable
            || direction == Some(Direction::Ref)
            || (direction == Some(Direction::Output) && scan.explicit_type());
        let default_net = self.default_nettype_at(self.word_loc(node).start);
        let net = scan
            .net
            .or((!variable).then_some(default_net.unwrap_or(NetType::Wire)));
        let mut view = self.view(ctx, node, &scan, net);
        view.reg = scan.reg;
        view.loc = self.name_loc(node);
        view
    }

    /// The view of the type a function's header writes before its name,
    /// a bit when it writes none (IEEE 1364-2005 §10.3.1; IEEE 1800
    /// §13.4): `None` for a function declared `void`. The lifetime keyword
    /// of the header is no qualifier of a variable.
    pub(super) fn return_view(&mut self, ctx: Ctx, node: &SyntaxNode) -> Option<View> {
        if node
            .children_with_tokens()
            .take_while(|element| element.kind() != NAME)
            .any(|element| element.kind() == KW_void)
        {
            return None;
        }
        let mut scan = self.scan(node);
        scan.qualifiers.clear();
        Some(self.view(ctx, node, &scan, None))
    }

    /// The view of a declaration from what its tokens say and the net
    /// type it declares, when it declares one.
    pub(super) fn view(
        &mut self,
        ctx: Ctx,
        node: &SyntaxNode,
        scan: &Scan,
        net: Option<NetType>,
    ) -> View {
        let loc = self.name_loc(node);
        for qualifier in &scan.qualifiers {
            let what = match *qualifier {
                "const" => "a const variable",
                "rand" => "a random variable",
                _ => "a variable lifetime qualifier",
            };
            self.unsupported(Section::AggregateTypes, loc, what);
        }
        // A single identifier can name a type parameter or a typedef.
        let (ty, ranged, signing) = if let Some(ty) = scan
            .type_name
            .as_ref()
            .and_then(|named| self.named_type(ctx, named, scan.signing, loc))
        {
            (ty, false, None)
        } else if let Some(operator) = &scan.type_expr {
            let ty = self.type_operator_type(ctx, operator, loc);
            let ranged = !ty.packed.is_empty();
            (self.builder.add_type(ty), ranged, None)
        } else {
            let element = match (scan.complex, scan.element) {
                (true, _) => {
                    self.unsupported(
                        Section::AggregateTypes,
                        loc,
                        "a struct, an enum, a union, a chandle or a type named by an identifier",
                    );
                    Element::Error
                }
                (false, Some(element)) => element,
                (false, None) => Element::Logic,
            };
            let (packed, ranged) = self.packed_dims(ctx, node);
            let ty = match packed {
                Some(packed) => self.make_type(element, scan.signing, packed, loc),
                None => self.builder.add_type(Type::ERROR),
            };
            (ty, ranged, scan.signing)
        };
        View {
            net,
            ty,
            ranged,
            signing,
            reg: scan.reg,
            net_named: scan.net.is_some(),
            typed: scan.explicit_type(),
            props: None,
            loc,
        }
    }

    /// The view of a variable declaration. A variable declared by the type
    /// operator writes `var` (IEEE 1800-2017 §6.23), as the typing layer
    /// requires of a declaration it reads; a port, a net and the result of a
    /// function do not.
    pub(super) fn variable_view(&mut self, ctx: Ctx, node: &SyntaxNode, scan: &Scan) -> View {
        let mut view = self.view(ctx, node, scan, None);
        if let Some(operator) = scan.type_expr.as_ref().filter(|_| !scan.variable) {
            view.ty = self.builder.add_type(Type::ERROR);
            self.error(
                Code::Syntax,
                self.loc(operator.syntax()),
                "a variable declared with a type reference requires `var`".to_owned(),
            );
        }
        view
    }

    /// The type operator gives a declaration the type of its operand
    /// (IEEE 1800-2017 §6.23). The grammar gives it no packed dimension.
    /// The typing layer finds the same error in a function that a constant
    /// expression calls, and [`Self::report`] keeps one of the two.
    fn type_operator_type(&mut self, ctx: Ctx, operator: &ast::DataType, loc: Loc) -> Type {
        if let Some(dim) = operator.packed_dimensions().next() {
            self.error(Code::Syntax, self.loc(&dim), TYPE_OPERATOR_RANGE.to_owned());
            return Type::ERROR;
        }
        let mut constants = RangeConstants {
            elaborator: self,
            ctx,
            at: loc,
            site: ConstantSite::Range,
            defining: None,
        };
        let Some(read) = constants.written_type(operator.syntax()) else {
            return Type::ERROR;
        };
        if let Some(ty) = super::plan::elaborated_type(&read) {
            return ty;
        }
        let operand = operator
            .type_expression()
            .and_then(|reference| reference.operand());
        let at = self.loc(operand.as_ref().unwrap_or(operator.syntax()));
        match read {
            DataType::Void => self.error(
                Code::Call,
                at,
                "a `void` result cannot supply a declaration's type".to_owned(),
            ),
            DataType::Vector(_) => self.error(
                Code::Range,
                at,
                "a packed dimension whose bounds are not 64-bit integers".to_owned(),
            ),
            _ => self.unsupported(
                Section::AggregateTypes,
                at,
                &format!("a type operator with an operand of type `{read}`"),
            ),
        }
        Type::ERROR
    }

    /// The view of a port of a task or a function whose dimensions are
    /// not read here, for a type the typing layer read.
    pub(super) fn unevaluated_view(&mut self, node: &SyntaxNode, scan: &Scan) -> View {
        let ranged = node.child_node(DIMENSION).is_some()
            || node
                .child_node(DATA_TYPE)
                .is_some_and(|ty| ty.child_node(DIMENSION).is_some());
        View {
            net: None,
            ty: self.builder.add_type(Type::ERROR),
            ranged,
            signing: scan.signing,
            reg: scan.reg,
            net_named: scan.net.is_some(),
            typed: scan.explicit_type(),
            props: None,
            loc: self.name_loc(node),
        }
    }

    /// The type of the type parameter or of the typedef a declaration's
    /// data type names, when it names one (IEEE 1800-2017 §6.18, §6.20.3).
    /// A range written after the name makes a packed array of the type
    /// (§7.4.1); a signing written around it is not read.
    fn named_type(
        &mut self,
        ctx: Ctx,
        named: &SyntaxNode,
        signing: Option<bool>,
        loc: Loc,
    ) -> Option<TypeId> {
        let path = named.child_node(PATH_EXPR)?;
        let at = self.loc(&path);
        let packaged = self
            .is_package_type(ctx, named)
            .then(|| self.package_type(ctx, &path, at));
        let name = match packaged {
            Some(_) => "",
            None => super::expr::simple_name(&path)?,
        };
        let visible = match packaged {
            Some(_) => None,
            None => Some(self.visible_declaration(ctx, name, at).0?),
        };
        let ty = match visible {
            None => packaged?,
            Some(LexicalDeclaration::Object(id)) => {
                let object = self.design().object(id);
                match &object.kind {
                    ObjKind::Param {
                        value: Some(Const::Type(ty)),
                        ..
                    } => *ty,
                    // A failed type parameter already has a diagnostic at
                    // its definition. Carry that error through its uses.
                    ObjKind::Param { value: None, .. }
                        if self.design().r#type(object.ty).is_error() =>
                    {
                        return Some(object.ty)
                    }
                    _ => return None,
                }
            }
            Some(LexicalDeclaration::NonValue(super::NonValueName::Typedef {
                read: Some(binding),
            })) => self.typedef_type(name, binding, at),
            _ => return None,
        };
        if signing.is_some() {
            self.unsupported(
                Section::AggregateTypes,
                loc,
                "a signing written with a type named by an identifier",
            );
            return Some(self.builder.add_type(Type::ERROR));
        }
        if named.child_node(DIMENSION).is_none() {
            return Some(ty);
        }
        // The name was reported where it names no type that was read.
        if self.design().r#type(ty).is_error() {
            return Some(ty);
        }
        let mut constants = RangeConstants {
            elaborator: self,
            ctx,
            at,
            site: ConstantSite::Range,
            defining: None,
        };
        let array = match param::packed_array_of_named(&mut constants, named) {
            Ok(Some(array)) => array,
            Ok(None) => {
                self.unsupported(Section::AggregateTypes, loc, param::SIGNED_ELEMENTS);
                Type::ERROR
            }
            Err(()) => Type::ERROR,
        };
        Some(self.builder.add_type(array))
    }

    /// The type a typedef of a package names (IEEE 1800-2017 §26.3).
    fn package_type(&mut self, ctx: Ctx, path: &SyntaxNode, at: Loc) -> TypeId {
        let mut constants = RangeConstants {
            elaborator: self,
            ctx,
            at,
            site: ConstantSite::Range,
            defining: None,
        };
        let name = path.child_text(PATH_NAME).unwrap_or_default();
        let ty = match constants.lookup_at(name, path) {
            Some(Value::Type(ty)) => ty,
            Some(Value::Error) | None => Type::ERROR,
            Some(_) => {
                let message = format!(
                    "`{}` is a value parameter and does not name a type",
                    path.text()
                );
                self.error(Code::Parameter, at, message);
                Type::ERROR
            }
        };
        self.builder.add_type(ty)
    }

    /// The view with the unpacked dimensions a name of the declaration
    /// adds, `reg mem [0:255]`. They stand before the unpacked dimensions
    /// of a type a typedef names, `mem_t ba [0:7]`, an array of eight
    /// `mem_t` (IEEE 1800-2017 §7.4.5).
    pub(super) fn with_unpacked(&mut self, ctx: Ctx, view: &View, item: &SyntaxNode) -> View {
        let ty = match self.unpacked_dims(ctx, item) {
            Some(dims) if dims.is_empty() => view.ty,
            Some(mut dims) => {
                let base = self.design().r#type(view.ty).clone();
                dims.extend(base.unpacked.iter().copied());
                self.builder.add_type(Type {
                    unpacked: dims,
                    ..base
                })
            }
            None => self.builder.add_type(Type::ERROR),
        };
        View { ty, ..view.clone() }
    }

    fn is_port(&self, def: DefId, name: &str) -> bool {
        let key = identifier_key(name);
        self.design()
            .def(def)
            .ports
            .iter()
            .filter(|port| !self.explicit_ports.contains(&port.loc))
            .any(|port| port.objects().any(|object| identifier_key(object) == key))
    }

    /// Reads the tokens of a declaration before its names.
    pub(super) fn scan(&self, node: &SyntaxNode) -> Scan {
        fn read(scan: &mut Scan, node: &SyntaxNode) {
            for element in node.children_with_tokens() {
                match element {
                    Node(node) => match node.kind() {
                        DECL_ITEM => return,
                        // Read as Verilog-2005, `reg` and a net type are a
                        // node of their own.
                        NET_TYPE => match node.first_token().map(|token| token.kind()) {
                            Some(KW_reg) => {
                                scan.variable = true;
                                scan.reg = true;
                            }
                            Some(kind) => scan.net = NetType::parse(kind.name()),
                            None => {}
                        },
                        SIGNING => read(scan, &node),
                        DATA_TYPE => {
                            let keyword = node.first_token().map(|token| token.kind());
                            let unread = matches!(
                                keyword,
                                Some(KW_struct | KW_union | KW_enum | KW_chandle | KW_virtual)
                            );
                            let named = node
                                .child_node(PATH_EXPR)
                                .or_else(|| node.child_node(CLASS_TYPE))
                                .is_some();
                            scan.complex = scan.complex || unread || named;
                            let one_name = node.child_node(PATH_EXPR).is_some_and(|path| {
                                let scoped = super::plan::qualified(&path).is_some();
                                path.child_nodes(PATH_NAME).count() == 1 + usize::from(scoped)
                                    && path.child_nodes(SELECT).next().is_none()
                            });
                            if one_name {
                                scan.type_name = Some(node.clone());
                            }
                            if node.child_node(TYPE_EXPR).is_some() {
                                scan.type_expr = Some(ast::DataType::from_syntax(node.clone()));
                            }
                            read(scan, &node);
                        }
                        _ => {}
                    },
                    Token(token) => match token.kind() {
                        KW_reg => scan.element = Some(Element::Logic),
                        KW_var => scan.variable = true,
                        KW_signed => scan.signing = Some(true),
                        KW_unsigned => scan.signing = Some(false),
                        KW_const => scan.qualifiers.push("const"),
                        KW_rand | KW_randc => scan.qualifiers.push("rand"),
                        KW_static | KW_automatic => scan.qualifiers.push("static"),
                        KW_event => scan.element = Some(Element::Event),
                        KW_chandle => scan.complex = true,
                        kind if kind.is_net_type() => scan.net = NetType::parse(kind.name()),
                        kind => scan.element = scan.element.or_else(|| element_of(kind)),
                    },
                }
            }
        }
        let mut scan = Scan::default();
        read(&mut scan, node);
        scan
    }

    /// The packed dimensions a declaration gives, and whether it gave any.
    /// Read every dimension for diagnostics, even after a failure.
    fn packed_dims(&mut self, ctx: Ctx, node: &SyntaxNode) -> (Option<Vec<Dim>>, bool) {
        let dims: Vec<_> = node
            .child_nodes(DIMENSION)
            .chain(
                node.child_node(DATA_TYPE)
                    .into_iter()
                    .flat_map(|ty| ty.child_nodes(DIMENSION)),
            )
            .map(|dim| self.dimension(ctx, &dim))
            .collect();
        let ranged = !dims.is_empty();
        (dims.into_iter().collect(), ranged)
    }

    /// One packed dimension, `[msb:lsb]`.
    fn dimension(&mut self, ctx: Ctx, dim: &SyntaxNode) -> Option<Dim> {
        let mut bounds = ast::exprs(dim);
        match (bounds.next(), bounds.next(), bounds.next()) {
            (Some(msb), Some(lsb), None) => match (self.bound(ctx, &msb), self.bound(ctx, &lsb)) {
                (Some(msb), Some(lsb)) => Some(Dim::new(msb, lsb)),
                _ => None,
            },
            _ => {
                self.unsupported(Section::Arrays, self.loc(dim), "a packed dimension");
                None
            }
        }
    }

    /// The unpacked dimensions a declared name adds, `reg mem [0:255]`.
    /// Read as Verilog-2005, a range after a name is a `SELECT` node;
    /// IEEE 1800 gives it a node of its own.
    fn unpacked_dims(&mut self, ctx: Ctx, item: &SyntaxNode) -> Option<Vec<Dim>> {
        let mut dims = Vec::new();
        for select in item.child_nodes(SELECT) {
            let bounds: Vec<SyntaxNode> = ast::exprs(&select).collect();
            let found = match bounds.as_slice() {
                [left, right] => match (self.bound(ctx, left), self.bound(ctx, right)) {
                    (Some(left), Some(right)) => Some(Dim::new(left, right)),
                    _ => None,
                },
                _ => {
                    self.unsupported(Section::Arrays, self.loc(&select), "an array dimension");
                    None
                }
            };
            dims.push(found);
        }
        for found in item.child_nodes(UNPACKED_DIMENSION) {
            let dim = UnpackedDimension::from_syntax(found);
            let loc = self.loc(dim.syntax());
            let unread = if dim.is_unbounded() {
                Some("a dynamic array")
            } else if dim.is_queue() {
                Some("a queue")
            } else if dim.is_associative() {
                Some("an associative array")
            } else {
                None
            };
            if let Some(what) = unread {
                self.unsupported(Section::DynamicArrays, loc, what);
                dims.push(None);
                continue;
            }
            let bounds: Vec<SyntaxNode> = dim.range().collect();
            let found = match bounds.as_slice() {
                [size] => self.bound(ctx, size).and_then(|size| {
                    if size > 0 {
                        Some(Dim::new(0, size - 1))
                    } else {
                        self.error(
                            Code::Range,
                            loc,
                            "an unpacked array size must be positive".to_owned(),
                        );
                        None
                    }
                }),
                [left, right] => match (self.bound(ctx, left), self.bound(ctx, right)) {
                    (Some(left), Some(right)) => Some(Dim::new(left, right)),
                    _ => None,
                },
                _ => {
                    self.unsupported(Section::Arrays, loc, "an array dimension");
                    None
                }
            };
            dims.push(found);
        }
        dims.into_iter().collect()
    }

    /// The value of a range bound in the declaring scope.
    fn bound(&mut self, ctx: Ctx, expr: &SyntaxNode) -> Option<i64> {
        self.bound_as(ctx, expr, ConstantSite::Range, "a range bound")
    }

    /// The value of a range bound, or of the index or of a bound of the
    /// select a non-ANSI header writes in a port or a module path writes in
    /// a terminal, in the declaring scope.
    pub(super) fn bound_as(
        &mut self,
        ctx: Ctx,
        expr: &SyntaxNode,
        site: ConstantSite,
        what: &str,
    ) -> Option<i64> {
        if expr.kind() == EXPR {
            // A string literal is a token directly inside EXPR. Let the
            // constant evaluator read its packed value.
            if let Some(inner) = expr.child_after_attributes() {
                return self.bound_as(ctx, &inner, site, what);
            }
        }
        let loc = self.loc(expr);
        if let Some(value) = crate::typing::literal::decimal_index(expr) {
            return Some(value);
        }
        if expr.kind() == NUMBER {
            if let Some(value) = self.literal_bound(expr) {
                return Some(value);
            }
        }
        match self.declaration_constant(ctx, expr, site) {
            // Keep a specific error on the operand. When the evaluator
            // reported only the failing parameter or function declaration,
            // also explain why this port has no binding.
            Value::Error
                if matches!(
                    site,
                    ConstantSite::PortSelect
                        | ConstantSite::PathTerminal
                        | ConstantSite::CheckTerminal
                ) =>
            {
                if !self.diagnostics.iter().any(|diagnostic| {
                    diagnostic.severity == Severity::Error
                        && diagnostic.loc.is_some_and(|at| loc.contains(at))
                }) {
                    self.error(site.code(), loc, format!("{what} could not be evaluated"));
                }
                None
            }
            Value::Error => None,
            value => match value {
                Value::Int(bits, sign) => Self::integer_bound(&bits, sign),
                _ => None,
            }
            .or_else(|| {
                self.error(
                    site.code(),
                    loc,
                    format!("{what} must be a known 64-bit integer"),
                );
                None
            }),
        }
    }

    pub(super) fn declaration_constant(
        &mut self,
        ctx: Ctx,
        expr: &SyntaxNode,
        site: ConstantSite,
    ) -> Value {
        let at = self.loc(expr);
        let mut constants = RangeConstants {
            elaborator: self,
            ctx,
            at,
            site,
            defining: None,
        };
        constants.expression(expr, None).value
    }

    /// The value of the specparam `index` of the scope at one delay corner,
    /// converted to the type of its declaration. `decl` is the declaration.
    pub(super) fn specparam_constant(
        &mut self,
        ctx: Ctx,
        decl: &SyntaxNode,
        index: usize,
        corner: DelayCorner,
    ) -> Value {
        let (value, diagnostics) =
            super::plan::specparam_at_corner(self.hierarchy, ctx.plan_scope, index, corner);
        let at = self.loc(decl);
        RangeConstants {
            elaborator: self,
            ctx,
            at,
            site: ConstantSite::PathDelay(corner),
            defining: None,
        }
        .record_diagnostics(&diagnostics);
        value
    }

    /// The range a `specparam` declaration writes before its names, read in
    /// the scope of the instance as the range of a specparam's type is
    /// (IEEE 1364-2005 §3.12; IEEE 1800 §6.20.5): a bound is a constant
    /// integer, and one that is not is reported at the bound with the code
    /// `parameter`. `decl` is the declaration and `range` its dimension.
    pub(super) fn specparam_range(
        &mut self,
        ctx: Ctx,
        decl: &SyntaxNode,
        range: &SyntaxNode,
    ) -> param::ResolvedType {
        let at = self.loc(range);
        let mut constants = RangeConstants {
            elaborator: self,
            ctx,
            at,
            site: ConstantSite::SpecparamRange,
            defining: None,
        };
        param::resolve_param_type(
            &mut constants,
            &param::ParamType::Written(decl.clone()),
            range,
        )
    }

    fn literal_bound(&mut self, number: &SyntaxNode) -> Option<i64> {
        use iapyx_value::Sign;
        let (value, signed) = match self.number(number) {
            Const::Int { value, signed } => (value, signed),
            // A range bound supplies no context width to a fill literal.
            Const::Fill(bit) => (iapyx_value::Vec4::from_bits(&[bit]), false),
            _ => return None,
        };
        let sign = if signed { Sign::Signed } else { Sign::Unsigned };
        Self::integer_bound(&value, sign)
    }

    fn integer_bound(value: &iapyx_value::Vec4, sign: iapyx_value::Sign) -> Option<i64> {
        let narrowed = value.resized(64, sign);
        if value.width() > 64 && narrowed.resized(value.width(), sign) != *value {
            return None;
        }
        let bits = narrowed.to_u64()?;
        if sign.is_signed() {
            Some(bits as i64)
        } else {
            i64::try_from(bits).ok()
        }
    }

    /// A type from an element, its signing and its packed dimensions. An
    /// atom type, a real, a string or an event takes no range.
    fn make_type(
        &mut self,
        element: Element,
        signing: Option<bool>,
        packed: Vec<Dim>,
        loc: Loc,
    ) -> TypeId {
        // A type that was not read was reported where it is written, and a
        // range after it says nothing more.
        if element == Element::Error {
            return self.builder.add_type(Type::ERROR);
        }
        if !packed.is_empty() && !matches!(element, Element::Logic | Element::Bit) {
            self.error(
                Code::Range,
                loc,
                format!("`{}` takes no range", element.name()),
            );
            return self.builder.add_type(Type::ERROR);
        }
        let signed = signing.unwrap_or_else(|| element.is_signed_by_default());
        self.builder.add_type(Type {
            element,
            packed,
            unpacked: Vec::new(),
            signed,
        })
    }
}

#[derive(Clone, Copy)]
pub(super) enum ConstantSite {
    Range,
    BlockParameter,
    InputDefault,
    OutputInitializer,
    PortSelect,
    /// The index or a bound of the select of a terminal of a module path
    /// (IEEE 1800 A.7.3 `constant_range_expression`).
    PathTerminal,
    /// A delay of a module path, or a pulse limit of one (IEEE 1800 A.7.4,
    /// A.2.4 `constant_mintypmax_expression`).
    PathDelay(DelayCorner),
    /// The index or a bound of the select of a signal of a system timing
    /// check (IEEE 1800 A.7.3 `constant_range_expression`).
    CheckTerminal,
    /// A limit, an offset, a threshold or a flag of a system timing check
    /// (IEEE 1800 §31.2, A.7.5.2).
    CheckConstant(DelayCorner),
    /// The index of an instance or of a generate block in a hierarchical
    /// name (IEEE 1800 §23.6).
    InstanceSelect,
    /// The range a `specparam` declaration writes before its names (IEEE
    /// 1364-2005 §3.12; IEEE 1800 §6.20.5), read for a `PATHPULSE$`
    /// specparam, whose limits take no width from it.
    SpecparamRange,
}

impl ConstantSite {
    pub(super) fn code(self) -> Code {
        match self {
            Self::Range | Self::InstanceSelect => Code::Range,
            Self::BlockParameter | Self::SpecparamRange => Code::Parameter,
            Self::InputDefault | Self::OutputInitializer | Self::PortSelect => Code::Port,
            Self::PathTerminal | Self::PathDelay(_) => Code::Path,
            Self::CheckTerminal | Self::CheckConstant(_) => Code::TimingCheck,
        }
    }

    /// A Verilog output variable initializer can read an earlier module
    /// specparam (IEEE 1364-2005 §3.12 and A.2.1.2), including through a
    /// signedness conversion (§5.5.2). A specify block reads the
    /// specparams, which are declared for its delays (IEEE 1800 §6.20.5).
    fn allows_specparam_values(self) -> bool {
        matches!(
            self,
            Self::OutputInitializer
                | Self::PathTerminal
                | Self::PathDelay(_)
                | Self::CheckTerminal
                | Self::CheckConstant(_)
        )
    }
}

/// A constant expression read where the design is being lowered, in the
/// scope of a block or of the instance: a range bound, a port initializer,
/// or the value of a parameter a block declares.
struct RangeConstants<'a, 'plan> {
    elaborator: &'a mut Elaborator<'plan>,
    ctx: Ctx,
    at: Loc,
    site: ConstantSite,
    /// The parameter a block declares whose type or value is being read:
    /// its name hides an enclosing one in the whole block, so a reference
    /// to it from its own declaration is a cycle (IEEE 1800 §6.20.1).
    defining: Option<String>,
}

/// The value of the parameter an object is, as a constant expression reads
/// it. `None` for an object that is not a parameter.
pub(crate) fn constant_of(design: &Design, object: &Object, ty: &Type) -> Option<Value> {
    let ObjKind::Param { value, .. } = &object.kind else {
        return None;
    };
    Some(constant_value(design, ty, value.as_ref()))
}

/// A parameter's value as the evaluator reads it: an array keeps the bounds
/// of its dimensions, from the outermost written.
fn constant_value(design: &Design, ty: &Type, value: Option<&Const>) -> Value {
    match value {
        Some(Const::Type(ty)) => Value::Type(design.r#type(*ty).clone()),
        Some(Const::Array(elements)) => array_value(&ty.unpacked, elements),
        Some(value @ (Const::Int { .. } | Const::Real(_) | Const::Str(_))) => scalar(value),
        Some(Const::Fill(_) | Const::Time { .. }) | None => Value::Error,
    }
}

fn array_value(dims: &[Dim], elements: &[Const]) -> Value {
    let Some((dim, rest)) = dims.split_first() else {
        return Value::Error;
    };
    Value::Array {
        left: i128::from(dim.left),
        right: i128::from(dim.right),
        elements: elements
            .iter()
            .map(|element| match element {
                Const::Array(inner) => array_value(rest, inner),
                Const::Fill(_) | Const::Time { .. } => Value::Error,
                value => scalar(value),
            })
            .collect(),
    }
}

fn scalar(value: &Const) -> Value {
    match value {
        Const::Int { value, signed } => Value::Int(
            value.clone(),
            if *signed {
                Sign::Signed
            } else {
                Sign::Unsigned
            },
        ),
        Const::Real(value) => Value::Real(*value),
        Const::Str(value) => Value::Str(value.clone()),
        Const::Fill(_) | Const::Time { .. } | Const::Type(_) | Const::Array(_) => Value::Error,
    }
}

impl Elaborator<'_> {
    /// A typedef in the plan holds its resolved type. Keep unsupported
    /// names too, so a cast can distinguish a type from a constant size.
    pub(super) fn declare_typedef_name(
        &mut self,
        ctx: Ctx,
        decl: &ast::TypedefDecl,
        ty: Option<TypeId>,
    ) {
        let Some(name) = decl.name() else {
            return;
        };
        let loc = self.name_loc(decl.syntax());
        let own = decl
            .syntax()
            .child_node(NAME)
            .map_or_else(|| decl.syntax().text_range(), |name| name.text_range());
        if ty.is_some() && self.typedef_name_is_taken(ctx, name, loc, own) {
            return;
        }
        self.non_value_names.entry(ctx.scope).or_default().insert(
            identifier_key(name).to_owned(),
            super::NonValueName::Typedef {
                read: ty.map(|ty| (loc, ty)),
            },
        );
    }

    /// Whether the scope already declares the name of a typedef written at
    /// `loc`: a typedef shares the names of its scope with the objects, the
    /// blocks, the instances and the subroutines of it (IEEE 1800-2017
    /// §3.13). The name is declared twice, at the later of the two with a
    /// note at the earlier. A parameter and another typedef of the name are
    /// the plan's to report, where it holds the first of the two.
    fn typedef_name_is_taken(&mut self, ctx: Ctx, name: &str, loc: Loc, own: TextRange) -> bool {
        if let Some(previous) = self.design().lookup(ctx.scope, name) {
            let previous = self.design().object(previous);
            if !matches!(previous.kind, ObjKind::Param { .. }) {
                let (later, first) = super::subroutine::later_of(loc, previous.loc);
                self.duplicate_object(name, later, first);
            }
            return true;
        }
        let taken = self
            .non_value_names
            .get(&ctx.scope)
            .and_then(|names| names.get(identifier_key(name)))
            .copied();
        let previous = match taken {
            None => return false,
            Some(super::NonValueName::Typedef { .. }) => return true,
            Some(
                super::NonValueName::Block(previous) | super::NonValueName::Clocking(previous),
            ) => Some(previous),
            Some(super::NonValueName::Subroutine(previous)) => {
                Some(self.design().subroutine(previous).loc)
            }
            // A generate block, an instance or a genvar the plan names.
            Some(_) => self.hierarchy.scopes[ctx.plan_scope]
                .other_declaration_than(name, Some(own))
                .map(|declared| self.loc(&declared)),
        };
        let (later, first) = previous.map_or((loc, loc), |previous| {
            super::subroutine::later_of(loc, previous)
        });
        self.duplicate_object(name, later, first);
        true
    }

    /// Check the order of the very declaration that supplied the type.
    fn typedef_type(&mut self, name: &str, (declared, ty): (Loc, TypeId), at: Loc) -> TypeId {
        if let Some(message) = param::typedef_order_error(name, declared, at) {
            self.report(param::early_typedef(at, message));
            return self.builder.add_type(Type::ERROR);
        }
        ty
    }

    /// Type and evaluate an expression using the objects visible where it
    /// was lowered. A connection can name an implicit net or a parameter
    /// that a later declaration in an intervening scope would otherwise hide.
    pub(super) fn with_expression_site<T>(
        &self,
        ctx: Ctx,
        loc: Loc,
        read: impl FnOnce(super::plan::Site<'_>) -> T,
    ) -> T {
        read(super::plan::Site {
            reference: Some(loc),
            in_specparam: true,
            declaration: &|name, at| self.expression_declaration(ctx, name, at.unwrap_or(loc)),
        })
    }

    /// The declaration visible to the typing evaluator at the use site.
    fn expression_declaration(
        &self,
        ctx: Ctx,
        name: &str,
        at: Loc,
    ) -> Option<super::plan::Declaration> {
        // The plan reads an import, which can hide a declaration around the
        // scope that writes it.
        if self.imported(ctx, name, at).is_some() {
            return None;
        }
        let (visible, later) = self.visible_declaration(ctx, name, at);
        let later = later
            .filter(|&id| self.reads_later_parameter(ctx, id))
            .map(LexicalDeclaration::Object);
        let declaration = match visible.or(later)? {
            // An earlier enclosing declaration is read past a later block
            // or instance. A call finds its subroutine in either order.
            found @ LexicalDeclaration::NonValue(
                super::NonValueName::Block(_)
                | super::NonValueName::GenerateBlock(_)
                | super::NonValueName::Instance(_)
                | super::NonValueName::Genvar(_),
            ) => self.visible_value(ctx, name, at).0.unwrap_or(found),
            found => found,
        };
        match declaration {
            LexicalDeclaration::Object(id) => {
                let design = self.design();
                let object = design.object(id);
                let declared = design.r#type(object.ty);
                if let Some(value) = constant_of(design, object, declared) {
                    // A parameter of a block hides the module's of the same
                    // name, so an argument reads the value the block gave it.
                    return Some(super::plan::Declaration::LoweredConstant {
                        ty: super::plan::data_type(declared),
                        value,
                    });
                }
                matches!(object.kind, ObjKind::Var | ObjKind::Net(_) | ObjKind::Event).then(|| {
                    let ty = super::plan::data_type(declared);
                    let owner = ctx.initializer.or(ctx.function);
                    if owner.is_some_and(|owner| {
                        matches!(
                            design.subroutine(owner).kind,
                            SubroutineKind::Function { returns: Some(result) } if result == id
                        )
                    }) {
                        return super::plan::Declaration::FunctionResult(ty);
                    }
                    // A variable of a subroutine, in its own scope or in a
                    // block of it, has its value from a call.
                    let mut scope = object.scope;
                    let local = loop {
                        match design.scope(scope).kind {
                            ScopeKind::Subroutine => break true,
                            ScopeKind::Instance | ScopeKind::Generate => break false,
                            _ => match design.scope(scope).parent {
                                Some(parent) => scope = parent,
                                None => break false,
                            },
                        }
                    };
                    if local {
                        super::plan::Declaration::Local(ty)
                    } else {
                        super::plan::Declaration::LoweredVariable(ty)
                    }
                })
            }
            // The plan resolves these at the position of the actual name.
            LexicalDeclaration::NonValue(
                super::NonValueName::Subroutine(_) | super::NonValueName::Typedef { read: Some(_) },
            ) => None,
            LexicalDeclaration::NonValue(super::NonValueName::Typedef { read: None }) => {
                Some(super::plan::Declaration::Typedef)
            }
            LexicalDeclaration::NonValue(kind) => Some(super::plan::Declaration::NoValue(
                self.value_error(kind, name),
            )),
        }
    }
}

impl RangeConstants<'_, '_> {
    fn is_defining(&self, name: &str) -> bool {
        self.defining.as_deref() == Some(identifier_key(name))
    }

    fn site_declaration(&self, name: &str) -> Option<super::plan::Declaration> {
        let at = self.reference_position()?;
        if self.is_defining(name) {
            return Some(super::plan::Declaration::DefiningParameter);
        }
        self.elaborator.expression_declaration(self.ctx, name, at)
    }

    fn reference_position(&self) -> Option<Loc> {
        self.ctx.in_process.then_some(self.at)
    }

    /// Reads a constant expression through the typing layer over the plan
    /// scope, where the expression stands at its declaration site.
    fn typed<T>(&self, read: impl FnOnce(super::plan::Site<'_>) -> T) -> T {
        read(super::plan::Site {
            reference: self.reference_position(),
            in_specparam: self.site.allows_specparam_values(),
            declaration: &|name, _| self.site_declaration(name),
        })
    }

    /// What the typing evaluator read of a constant expression of the
    /// finished plan: its diagnostics are reported.
    fn record(&mut self, result: super::plan::ExpressionResult) -> Read {
        self.record_diagnostics(&result.diagnostics);
        Read {
            value: result.value,
            ty: result.ty,
        }
    }

    fn record_diagnostics(&mut self, diagnostics: &[crate::design::Diagnostic]) {
        for diagnostic in diagnostics {
            // A construct elaboration does not read keeps its section, and
            // an escape a literal writes is the literal's, reported once with
            // the one the lowering of the expression reports; a name a
            // constant function declares twice waits until every scope is
            // lowered; an error of the grammar keeps the code the lowering
            // of the declaration reports it under, once with it; any other error of the language is the range's, the
            // port's or the parameter's.
            if matches!(diagnostic.code, Code::Unsupported | Code::Undeclared) {
                self.elaborator.hierarchy_diagnostic(diagnostic);
                continue;
            }
            if diagnostic.code == Code::Duplicate {
                self.elaborator.hold_duplicate(diagnostic);
                continue;
            }
            let loc = diagnostic.loc.unwrap_or(self.at);
            let message = diagnostic.message.clone();
            let code = match diagnostic.code {
                Code::Literal | Code::Syntax => diagnostic.code,
                _ => self.site.code(),
            };
            self.elaborator.error(code, loc, message);
        }
    }
}

impl Expressions for RangeConstants<'_, '_> {
    fn expression(&mut self, node: &SyntaxNode, target: Option<&DataType>) -> Read {
        let corner = match self.site {
            ConstantSite::PathDelay(corner) | ConstantSite::CheckConstant(corner) => corner,
            _ => DelayCorner::Typ,
        };
        let result = self.typed(|site| {
            super::plan::expression_at_corner(
                self.elaborator.hierarchy,
                self.ctx.plan_scope,
                node,
                target,
                site,
                corner,
            )
        });
        self.record(result)
    }

    fn written_type(&mut self, node: &SyntaxNode) -> Option<DataType> {
        let read = self.typed(|site| {
            super::plan::type_resolved(
                self.elaborator.hierarchy,
                self.ctx.plan_scope,
                node,
                site,
                |evaluator| super::plan::written_type(evaluator, node),
            )
        });
        self.record_diagnostics(&read.diagnostics);
        read.found
    }

    fn unpacked_dimension(&mut self, node: &SyntaxNode) -> Option<ArrayDimension> {
        let read = self.typed(|site| {
            super::plan::type_resolved(
                self.elaborator.hierarchy,
                self.ctx.plan_scope,
                node,
                site,
                |evaluator| super::plan::written_dimension(evaluator, node),
            )
        });
        self.record_diagnostics(&read.diagnostics);
        read.found
    }

    fn expression_in_width(&mut self, node: &SyntaxNode, width: Option<u32>) -> Read {
        let result = self.typed(|site| {
            super::plan::in_width_resolved(
                self.elaborator.hierarchy,
                self.ctx.plan_scope,
                node,
                width,
                site,
            )
        });
        self.record(result)
    }

    fn lookup_at(&mut self, name: &str, at: &SyntaxNode) -> Option<Value> {
        self.typed(|site| {
            super::plan::lookup_resolved(
                self.elaborator.hierarchy,
                self.ctx.plan_scope,
                name,
                at,
                site,
            )
        })
        .unwrap_or_else(|diagnostic| {
            self.elaborator.report(diagnostic);
            Some(Value::Error)
        })
    }

    fn report(&mut self, node: &SyntaxNode, message: String) {
        self.elaborator
            .error(self.site.code(), self.elaborator.loc(node), message);
    }

    fn unsupported_type(&mut self, node: &SyntaxNode, what: &str) {
        // A type this stage does not read is reported under the parameters,
        // as the plan reports one, and not as a constant expression it
        // cannot read.
        if matches!(
            self.site,
            ConstantSite::BlockParameter | ConstantSite::SpecparamRange
        ) {
            self.elaborator
                .unsupported(Section::Parameters, self.elaborator.loc(node), what);
            return;
        }
        self.elaborator
            .unsupported(Section::Typing, self.elaborator.loc(node), what);
    }

    fn unsupported_typedef(&mut self, node: &SyntaxNode, what: &str) {
        self.elaborator
            .unsupported(Section::AggregateTypes, self.elaborator.loc(node), what);
    }
}
