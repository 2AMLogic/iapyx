//! Declarations: the objects a scope declares, and their types.
//!
//! A declaration is read as a view of the object it names: a net of a type
//! or a variable, the type, and whether a range was given. A port of a
//! header that lists names (IEEE 1364-2005 §12.3.3) is declared twice,
//! once by its direction and once by its net or variable declaration, and
//! the two views have to agree; a port of a header that declares its ports
//! has one view.

use iapyx_syntax::ast::{self, AstNode, ModuleDecl, UnpackedDimension};
use iapyx_syntax::SyntaxElement::{Node, Token};
use iapyx_syntax::SyntaxKind::*;
use iapyx_syntax::SyntaxNode;

use super::expr::expression_children;
use super::{direction_of, element_of, interface_port, net_type, Ctx, DefId, Elaborator};
use crate::design::{
    Code, Const, Diagnostic, Dim, Direction, Element, Loc, NetProps, NetType, ObjKind, Object,
    Port, Section, Type, TypeId,
};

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
    /// A net's strength, charge and delay.
    pub props: Option<NetProps>,
    pub loc: Loc,
}

/// What the tokens of a declaration say before its names.
#[derive(Debug, Default)]
struct Scan {
    element: Option<Element>,
    /// An explicit variable kind, or a Verilog-2005 `reg` port.
    variable: bool,
    reg: bool,
    net: Option<NetType>,
    signing: Option<bool>,
    /// A struct, an enum, a union, a chandle, or a type named by an
    /// identifier.
    complex: bool,
    /// `const`, `rand`, `randc`, `static` or `automatic`.
    qualifiers: Vec<&'static str>,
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
        for import in header.imports() {
            let loc = self.loc(import.syntax());
            self.unsupported(
                Section::Packages,
                loc,
                "a package import in a module header",
            );
        }
        if let Some(params) = header.params() {
            self.declare_params(ctx, params.syntax());
        }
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
        for node in nodes {
            match node.kind() {
                PORT_DECL => {}
                PORT if ansi => {
                    let Some(path) = node.child_node(PATH_EXPR) else {
                        continue;
                    };
                    let view = inherited.clone().unwrap_or_else(|| View {
                        net: Some(NetType::Wire),
                        ty: self.scalar(Element::Logic),
                        ranged: false,
                        signing: None,
                        reg: false,
                        net_named: false,
                        props: None,
                        loc: self.loc(&path),
                    });
                    let loc = self.loc(&path);
                    let name = path.child_text(PATH_NAME).unwrap_or_default();
                    let object = self.port_object(ctx, name, loc, direction, Some(&view), None);
                    self.declare(object);
                    continue;
                }
                PORT => {
                    if node.child_node(CONCAT).is_some() {
                        let loc = self.loc(&node);
                        self.unsupported(Section::Ports, loc, "a concatenated port expression");
                    }
                    continue;
                }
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
            let bare = node
                .children_with_tokens()
                .all(|part| part.is_trivia() || part.kind() == DECL_ITEM);
            let view = if bare {
                inherited
                    .clone()
                    .unwrap_or_else(|| self.port_view(&node, direction))
            } else {
                self.port_view(&node, direction)
            };
            inherited = Some(view.clone());
            for item in decl.names() {
                let Some(name) = item.name() else {
                    continue;
                };
                let loc = self.name_loc(item.syntax());
                let view = self.with_unpacked(&view, item.syntax());
                let object = self.port_object(ctx, name, loc, direction, Some(&view), None);
                self.declare(object);
            }
            // An initializer in the header, `output reg q = 1`, runs like
            // one in the body (IEEE 1364-2005 §12.3.3).
            // An input's default applies only to a connection left out
            // (IEEE 1800 §23.2.2.4); the design has no such binding yet,
            // and driving it would override a connected actual.
            if direction == Some(Direction::Input) {
                for item in node.child_nodes(DECL_ITEM) {
                    if expression_children(&item).is_empty() {
                        continue;
                    }
                    let loc = self.loc(&item);
                    let name = item.child_text(NAME).unwrap_or_default().to_owned();
                    self.unsupported(
                        Section::Ports,
                        loc,
                        &format!("the default value of the input port `{name}`"),
                    );
                }
                continue;
            }
            self.declaration_assignments(ctx, &node, view.net.is_none());
        }
    }

    /// Declares the parameters of a `parameter` or `localparam`
    /// declaration, or of a header's `#( ... )` (IEEE 1364-2005 §12.2).
    /// The type a declaration or a list item names goes with the
    /// assignments that follow it, up to the next comma.
    pub(crate) fn declare_params(&mut self, ctx: Ctx, node: &SyntaxNode) {
        // A header's `#( ... )` holds one declaration per item of its list.
        let items: Vec<SyntaxNode> = node.child_nodes(PARAM_DECL).collect();
        if items.is_empty() {
            self.declare_param_list(ctx, node);
        } else {
            for item in items {
                self.declare_param_list(ctx, &item);
            }
        }
    }

    /// One `parameter [type] name = value {, name = value}` declaration.
    fn declare_param_list(&mut self, ctx: Ctx, node: &SyntaxNode) {
        let local = node.first_token_text() == Some("localparam");
        let mut element: Option<Element> = None;
        let mut signing: Option<bool> = None;
        let mut dims: Vec<Dim> = Vec::new();
        for child in node.children_with_tokens() {
            match child {
                Token(token) if token.is_trivia() => {}
                Token(token) => match token.kind() {
                    KW_parameter | KW_localparam | KW_type => {
                        element = None;
                        signing = None;
                        dims.clear();
                        if token.kind() == KW_type {
                            self.unsupported(
                                Section::AggregateTypes,
                                self.token_loc(&token),
                                "a type parameter",
                            );
                        }
                    }
                    kind => match element_of(kind) {
                        Some(found) => element = Some(found),
                        None => match kind {
                            KW_signed => signing = Some(true),
                            KW_unsigned => signing = Some(false),
                            _ => {}
                        },
                    },
                },
                Node(found) => match found.kind() {
                    PARAM_ASSIGN => {
                        let Some(name) = found.child_text(NAME) else {
                            continue;
                        };
                        let loc = self.name_loc(&found);
                        let keyword = if local { "localparam" } else { "parameter" };
                        self.unsupported(
                            Section::Parameters,
                            loc,
                            &format!("the value of {keyword} `{name}`"),
                        );
                        // An untyped parameter has the type of its value.
                        let ty = match element {
                            Some(element) => {
                                self.make_type(element, signing, &dims, Vec::new(), loc)
                            }
                            None => self.builder.add_type(Type::ERROR),
                        };
                        self.declare(Object {
                            name: name.to_owned(),
                            scope: ctx.scope,
                            kind: ObjKind::Param {
                                local,
                                default: None,
                                value: None,
                            },
                            ty,
                            port: None,
                            implicit: false,
                            net: None,
                            loc,
                        });
                    }
                    DIMENSION => {
                        if let Some(dim) = self.dimension(&found) {
                            dims.push(dim);
                        }
                    }
                    SIGNING => {
                        signing = Some(
                            found
                                .descendant_tokens()
                                .any(|token| token.kind() == KW_signed),
                        );
                    }
                    DATA_TYPE => {
                        let loc = self.loc(&found);
                        self.unsupported(
                            Section::AggregateTypes,
                            loc,
                            "a parameter of a struct, an enum, a union or a named type",
                        );
                        element = Some(Element::Error);
                    }
                    _ => {}
                },
            }
        }
    }

    /// Lowers the default of every parameter of a declaration, once every
    /// object of the scope is declared.
    pub(crate) fn param_defaults(&mut self, ctx: Ctx, node: &SyntaxNode) {
        let decl = ast::ParamDecl::from_syntax(node.clone());
        for assign in decl.assignments() {
            let Some(name) = assign.name() else {
                continue;
            };
            let Some(object) = self.lookup(ctx, name) else {
                continue;
            };
            let loc = self.name_loc(assign.syntax());
            let default = assign.value().map(|value| {
                if value.kind() == DATA_TYPE {
                    self.unsupported(Section::AggregateTypes, loc, "a type parameter");
                    self.unread_expr(loc)
                } else {
                    self.lower_expr(ctx, &value)
                }
            });
            self.builder.set_param_default(object, default);
        }
    }

    /// Declares the nets of a net declaration.
    pub(crate) fn declare_net(&mut self, ctx: Ctx, def: DefId, node: &SyntaxNode) {
        let decl = ast::NetDecl::from_syntax(node.clone());
        let Some(net) = decl.net_type().and_then(net_type) else {
            return;
        };
        if let Some(kind) = node.child_node(VECTOR_KIND) {
            let keyword = kind.first_token_text().unwrap_or_default();
            self.unsupported(
                Section::Nets,
                self.loc(&kind),
                &format!("a `{keyword}` net modifier"),
            );
        }
        let scan = self.scan(node);
        let view = self.view(node, &scan, Some(net));
        let props = self.net_props(ctx, node);
        for item in decl.names() {
            let Some(name) = item.name() else {
                continue;
            };
            let loc = self.name_loc(item.syntax());
            let named = self.with_unpacked(&view, item.syntax());
            let view = View {
                loc,
                props: props.clone(),
                ..named
            };
            let object = Object {
                name: name.to_owned(),
                scope: ctx.scope,
                kind: ObjKind::Net(net),
                ty: view.ty,
                port: None,
                implicit: false,
                net: props.clone(),
                loc,
            };
            if self.is_port(def, name) && self.lookup(ctx, name).is_none() {
                self.port_data.insert((ctx.instance, name.to_owned()), view);
            } else {
                self.declare(object);
            }
        }
    }

    /// Declares the variables of a `reg`, `integer`, `real`, `time` or
    /// `realtime` declaration (IEEE 1364-2005 clause 3; IEEE 1800 §6.3).
    pub(crate) fn declare_var(&mut self, ctx: Ctx, def: DefId, node: &SyntaxNode) {
        let decl = ast::VarDecl::from_syntax(node.clone());
        let scan = self.scan(node);
        let view = self.view(node, &scan, None);
        for item in decl.names() {
            let Some(name) = item.name() else {
                continue;
            };
            let loc = self.name_loc(item.syntax());
            let view = self.with_unpacked(&view, item.syntax());
            let view = View { loc, ..view };
            let object = Object {
                name: name.to_owned(),
                scope: ctx.scope,
                kind: ObjKind::Var,
                ty: view.ty,
                port: None,
                implicit: false,
                net: None,
                loc,
            };
            if self.is_port(def, name) && self.lookup(ctx, name).is_none() {
                self.port_data.insert((ctx.instance, name.to_owned()), view);
            } else {
                self.declare(object);
            }
        }
    }

    /// Declares the events of an `event` declaration.
    pub(crate) fn declare_event(&mut self, ctx: Ctx, def: DefId, node: &SyntaxNode) {
        for item in node.child_nodes(DECL_ITEM) {
            let Some(name) = item.child_text(NAME) else {
                continue;
            };
            let loc = self.name_loc(&item);
            let ty = self.scalar(Element::Event);
            if self.is_port(def, name) && self.lookup(ctx, name).is_none() {
                self.port_data.insert(
                    (ctx.instance, name.to_owned()),
                    View {
                        net: None,
                        ty,
                        ranged: false,
                        signing: None,
                        reg: false,
                        net_named: false,
                        props: None,
                        loc,
                    },
                );
            } else {
                self.declare(Object {
                    name: name.to_owned(),
                    scope: ctx.scope,
                    kind: ObjKind::Event,
                    ty,
                    port: None,
                    implicit: false,
                    net: None,
                    loc,
                });
            }
        }
    }

    /// Remembers what an `input`, `output` or `inout` declaration of the
    /// body says about its ports.
    pub(crate) fn record_port(&mut self, ctx: Ctx, def: DefId, node: &SyntaxNode) {
        let decl = ast::PortDecl::from_syntax(node.clone());
        let view = self.port_view(node, decl.direction().and_then(direction_of));
        for item in decl.names() {
            let Some(name) = item.name() else {
                continue;
            };
            let loc = self.name_loc(item.syntax());
            let key = (ctx.instance, name.to_owned());
            if !self.is_port(def, name) {
                self.error(
                    Code::Port,
                    loc,
                    format!("`{name}` is not in the port list of the module"),
                );
            } else if let Some(previous) = self.port_views.get(&key).map(|view| view.loc) {
                self.report(
                    Diagnostic::error(
                        Code::Duplicate,
                        loc,
                        format!("`{name}` is declared twice as a port"),
                    )
                    .with_note(previous, "it was declared here".to_owned()),
                );
            } else {
                self.port_views.insert(
                    key,
                    View {
                        loc,
                        ..view.clone()
                    },
                );
            }
        }
    }

    /// Declares the ports of a header that lists names, from the views
    /// their declarations gave, and reports a port nothing declares.
    pub(crate) fn finish_ports(&mut self, ctx: Ctx, def: DefId) {
        let ports: Vec<Port> = self.design().def(def).ports.clone();
        for port in ports {
            let name = port.name.as_str();
            if self.lookup(ctx, name).is_some() {
                // A port the header declares, already declared.
                continue;
            }
            let key = (ctx.instance, port.name.clone());
            let view = self.port_views.remove(&key);
            let data = self.port_data.remove(&key);
            let Some(direction) = port.direction else {
                let loc = data.as_ref().map_or(port.loc, |data| data.loc);
                self.error(
                    Code::Port,
                    loc,
                    format!("the port `{name}` has no input, output or inout declaration"),
                );
                if let Some(data) = data {
                    let kind = data.net.map_or(ObjKind::Var, ObjKind::Net);
                    self.declare(Object {
                        name: port.name.clone(),
                        scope: ctx.scope,
                        kind,
                        ty: data.ty,
                        port: None,
                        implicit: false,
                        net: data.props.clone(),
                        loc,
                    });
                }
                continue;
            };
            let object =
                self.port_object(ctx, name, port.loc, Some(direction), view.as_ref(), data);
            self.declare(object);
        }
        self.builder.sort_scope(ctx.scope);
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
            (Some(view), Some(data)) => {
                let net = self.agreeing_net(name, keyword, view, &data);
                let ty = self.agreeing_type(name, keyword, view, &data);
                (net, ty, data.props.or_else(|| view.props.clone()))
            }
            (None, None) => (Some(NetType::Wire), self.scalar(Element::Logic), None),
        };
        if net.is_some()
            && !had_net_declaration
            && view.is_some_and(|view| {
                !view.net_named && self.directives_at(view.loc.start).default_nettype.is_none()
            })
        {
            self.error(
                Code::Port,
                loc,
                format!("the port `{name}` requires a net type under `default_nettype none`"),
            );
        }
        if net.is_none() && direction == Some(Direction::Inout) {
            self.error(
                Code::Port,
                loc,
                format!("the inout port `{name}` must be a net"),
            );
        }
        if reg == Some(true) && direction == Some(Direction::Input) {
            self.error(
                Code::Port,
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
            net: props,
            loc,
        }
    }

    /// The net type two views agree on. An `output` port declared without
    /// a net type may be declared a variable in the other declaration; an
    /// `input` or `inout` port, or a port declared with a net type or with
    /// `reg`, may not (IEEE 1364-2005 §12.3.3).
    fn agreeing_net(
        &mut self,
        name: &str,
        keyword: &str,
        view: &View,
        data: &View,
    ) -> Option<NetType> {
        let variable = view.net.is_none();
        match data.net {
            None if variable || keyword == "output" => None,
            None => {
                self.error(
                    Code::Port,
                    data.loc,
                    format!("the {keyword} port `{name}` is also declared as a variable"),
                );
                None
            }
            Some(net) => {
                if variable {
                    self.error(
                        Code::Port,
                        data.loc,
                        format!("the {keyword} port `{name}` is also declared as a net"),
                    );
                } else if view.net_named && view.net != Some(net) {
                    self.error(
                        Code::Port,
                        data.loc,
                        format!(
                            "the port `{name}` is declared as a `{}` net and as a `{}` net",
                            view.net.map_or("", NetType::name),
                            net.name()
                        ),
                    );
                }
                Some(net)
            }
        }
    }

    /// The type two views agree on: a range in one declaration and not in
    /// the other is a disagreement, as are two different ranges.
    fn agreeing_type(&mut self, name: &str, keyword: &str, view: &View, data: &View) -> TypeId {
        let other = format!("its {keyword} declaration");
        let report = |this: &mut Self, message: String| this.error(Code::Port, data.loc, message);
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
            (true, true)
                if self.design().r#type(view.ty).packed
                    != self.design().r#type(data.ty).packed =>
            {
                let left = self.design().r#type(view.ty).name();
                let right = self.design().r#type(data.ty).name();
                report(
                    self,
                    format!("the port `{name}` is declared as `{left}` and as `{right}`"),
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
    fn port_view(&mut self, node: &SyntaxNode, direction: Option<Direction>) -> View {
        let scan = self.scan(node);
        if direction == Some(Direction::Ref) {
            self.unsupported(
                Section::Ports,
                self.word_loc(node),
                "a reference port binding",
            );
        }
        let variable = scan.variable
            || direction == Some(Direction::Ref)
            || (direction == Some(Direction::Output) && (scan.element.is_some() || scan.complex));
        let default_net = self
            .directives_at(self.word_loc(node).start)
            .default_nettype;
        let net = scan
            .net
            .or((!variable).then_some(default_net.unwrap_or(NetType::Wire)));
        let mut view = self.view(node, &scan, net);
        view.reg = scan.reg;
        view.loc = self.name_loc(node);
        view
    }

    /// The view of a declaration from what its tokens say and the net
    /// type it declares, when it declares one.
    fn view(&mut self, node: &SyntaxNode, scan: &Scan, net: Option<NetType>) -> View {
        let loc = self.name_loc(node);
        for qualifier in &scan.qualifiers {
            let what = match *qualifier {
                "const" => "a const variable",
                "rand" => "a random variable",
                _ => "a variable lifetime qualifier",
            };
            self.unsupported(Section::AggregateTypes, loc, what);
        }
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
        let (packed, ranged) = self.packed_dims(node);
        let ty = self.make_type(element, scan.signing, &packed, Vec::new(), loc);
        View {
            net,
            ty,
            ranged,
            signing: scan.signing,
            reg: scan.reg,
            net_named: scan.net.is_some(),
            props: None,
            loc,
        }
    }

    /// The view with the unpacked dimensions a name of the declaration
    /// adds, `reg mem [0:255]`.
    fn with_unpacked(&mut self, view: &View, item: &SyntaxNode) -> View {
        let Some(dims) = self.unpacked_dims(item) else {
            return view.clone();
        };
        if dims.is_empty() {
            return view.clone();
        }
        let base = self.design().r#type(view.ty).clone();
        let ty = self.builder.add_type(Type {
            unpacked: dims,
            ..base
        });
        View { ty, ..view.clone() }
    }

    fn is_port(&self, def: DefId, name: &str) -> bool {
        self.design()
            .def(def)
            .ports
            .iter()
            .any(|port| port.name == name)
    }

    /// Reads the tokens of a declaration before its names.
    fn scan(&self, node: &SyntaxNode) -> Scan {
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
                            Some(kind) => scan.net = net_type(kind.name()),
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
                                .or_else(|| node.child_node(TYPE_EXPR))
                                .is_some();
                            scan.complex = scan.complex || unread || named;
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
                        kind if kind.is_net_type() => scan.net = net_type(kind.name()),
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
    fn packed_dims(&mut self, node: &SyntaxNode) -> (Vec<Dim>, bool) {
        let nodes: Vec<SyntaxNode> = node
            .child_nodes(DIMENSION)
            .chain(
                node.child_node(DATA_TYPE)
                    .into_iter()
                    .flat_map(|ty| ty.child_nodes(DIMENSION)),
            )
            .collect();
        let ranged = !nodes.is_empty();
        let dims = nodes.iter().filter_map(|dim| self.dimension(dim)).collect();
        (dims, ranged)
    }

    /// One packed dimension, `[msb:lsb]`.
    fn dimension(&mut self, dim: &SyntaxNode) -> Option<Dim> {
        let mut bounds = ast::exprs(dim);
        match (bounds.next(), bounds.next(), bounds.next()) {
            (Some(msb), Some(lsb), None) => match (self.bound(&msb), self.bound(&lsb)) {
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
    fn unpacked_dims(&mut self, item: &SyntaxNode) -> Option<Vec<Dim>> {
        let mut dims = Vec::new();
        for select in item.child_nodes(SELECT) {
            let bounds: Vec<SyntaxNode> = ast::exprs(&select).collect();
            match bounds.as_slice() {
                [left, right] => {
                    if let (Some(left), Some(right)) = (self.bound(left), self.bound(right)) {
                        dims.push(Dim::new(left, right));
                    }
                }
                _ => self.unsupported(Section::Arrays, self.loc(&select), "an array dimension"),
            }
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
                continue;
            }
            let bounds: Vec<SyntaxNode> = dim.range().collect();
            let found = match bounds.as_slice() {
                [size] => self.bound(size).and_then(|size| {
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
                [left, right] => match (self.bound(left), self.bound(right)) {
                    (Some(left), Some(right)) => Some(Dim::new(left, right)),
                    _ => None,
                },
                _ => {
                    self.unsupported(Section::Arrays, loc, "an array dimension");
                    None
                }
            };
            if let Some(found) = found {
                dims.push(found);
            }
        }
        Some(dims)
    }

    /// The value of a range bound: an integer literal, or a signed one. A
    /// bound that is anything else is a constant expression, which
    /// elaboration does not evaluate yet.
    fn bound(&mut self, expr: &SyntaxNode) -> Option<i64> {
        if expr.kind() == EXPR {
            return expr.children().next().and_then(|inner| self.bound(&inner));
        }
        let loc = self.loc(expr);
        let value = match expr.kind() {
            NUMBER => self.literal_bound(expr, false),
            UNARY_EXPR => {
                let unary = ast::UnaryExpr::from_syntax(expr.clone());
                match (unary.op(), unary.operand()) {
                    (Some(op @ ("+" | "-")), Some(operand)) => {
                        self.literal_bound(&operand, op == "-")
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        if value.is_none() {
            self.unsupported(
                Section::Typing,
                loc,
                "a range bound that is not a known integer literal representable in 64 bits",
            );
        }
        value
    }

    fn literal_bound(&mut self, number: &SyntaxNode, negate: bool) -> Option<i64> {
        use iapyx_value::Sign;
        if number.kind() != NUMBER {
            return None;
        }
        // A plain decimal bound may use the full range of the design's indices.
        if number.first_token()?.kind() == INT_NUMBER && number.first_token() == number.last_token()
        {
            let value: i128 = number.first_token_text()?.replace('_', "").parse().ok()?;
            return i64::try_from(if negate { -value } else { value }).ok();
        }
        let (mut value, signed) = match self.number(number) {
            Const::Int { value, signed } => (value, signed),
            // A range bound supplies no context width to a fill literal.
            Const::Fill(bit) => (iapyx_value::Vec4::from_bits(&[bit]), false),
            _ => return None,
        };
        let sign = if signed { Sign::Signed } else { Sign::Unsigned };
        if negate {
            value = value.neg(value.width(), sign);
        }
        let narrowed = value.resized(64, sign);
        if value.width() > 64 && narrowed.resized(value.width(), sign) != value {
            return None;
        }
        let bits = narrowed.to_u64()?;
        if signed {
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
        packed: &[Dim],
        unpacked: Vec<Dim>,
        loc: Loc,
    ) -> TypeId {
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
            packed: packed.to_vec(),
            unpacked,
            signed,
        })
    }
}
