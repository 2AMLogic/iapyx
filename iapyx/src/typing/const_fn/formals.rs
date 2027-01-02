//! Resolve the argument types of a constant function before binding actual values.
//! The ports and the declarations of a non-ANSI body are read in source order,
//! each with what the body declares above it (IEEE 1364-2005 clause 10, IEEE
//! 1800-2017 §13.3). A direction and its completing declaration can be
//! separated by declarations that query the types of other arguments.

use std::collections::{BTreeMap, HashMap, HashSet};

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::text::{TextRange, TextSize};
use iapyx_syntax::{SyntaxKind, SyntaxNode};
use iapyx_value::Sign;

use super::{unread, validate, Evaluator, Frame, FrameMode, Local, SignatureNames, SignatureScope};
use crate::typing::data_type::DataType;
use crate::typing::declaration::{declares_enum, enum_member_names, name_range};
use crate::typing::diagnostics::Diagnostics;
use crate::typing::scope::{identifier_key, Binding, Resolver};

/// Who asks for the types of the arguments.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Asker {
    /// A constant call, which needs every type: the first argument that has
    /// none ends the reading.
    ConstantCall,
    /// Elaboration of a function, which declares each argument with what
    /// could be read of it.
    Function,
    /// Elaboration of a task.
    Task,
}

impl Asker {
    fn subroutine(self) -> &'static str {
        match self {
            Self::ConstantCall => "constant function",
            Self::Function => "function",
            Self::Task => "task",
        }
    }
}

/// The types of one argument, each `None` where it was not read.
#[derive(Clone, Debug, Default)]
pub(crate) struct ArgumentType {
    /// The type the direction declaration writes, with the dimensions after
    /// the name. Read for elaboration alone.
    pub(crate) declared: Option<DataType>,
    /// The type of the argument, with what a declaration of the body
    /// completes it with.
    pub(crate) ty: Option<DataType>,
}

/// The types of `ports`, by position, and whether the reading ended with no
/// error of its own. `function` can be the syntax of a task.
pub(super) fn resolve(
    evaluator: &mut Evaluator<'_>,
    function: &ast::FunctionDecl,
    ports: &[ast::TfPort],
    declaring_scope: &dyn Resolver,
    range: TextRange,
    asker: Asker,
) -> (Vec<ArgumentType>, bool) {
    let mut signature = FormalTypes::new(function, ports, asker);
    let mut frame = Frame::signature(evaluator.scope, function);
    // The ports of a header stand above the whole body.
    let mut read = signature.read_ready(evaluator, declaring_scope, &mut frame);
    if read.is_some() && signature.unresolved() {
        // A body parameter used in a completion can itself call this
        // function. Charge the same depth as a constant call.
        read = evaluator.one_call_deep(range, |evaluator| {
            signature.read_body(evaluator, function, declaring_scope, &mut frame)
        });
    }
    let types = signature
        .formals
        .into_iter()
        .map(|formal| ArgumentType {
            declared: formal.declared,
            ty: formal.ty,
        })
        .collect();
    (types, read.is_some())
}

/// The written base (inherited by a comma continuation) and the final
/// argument type are distinct: only the latter includes a body completion.
struct Formal<'a> {
    port: &'a ast::TfPort,
    base: Option<(DataType, bool)>,
    completion: Option<(ast::VarDecl, ast::DeclItem)>,
    body_type: Option<DataType>,
    declared: Option<DataType>,
    ty: Option<DataType>,
    /// Whether the frame of the body holds the argument, and then whether
    /// it holds the final type.
    bound: Option<bool>,
}

impl Formal<'_> {
    fn finish(
        &mut self,
        signature: &mut Evaluator<'_>,
        header: Option<&SyntaxNode>,
        item: Option<&ast::DeclItem>,
        asker: Asker,
    ) -> Option<()> {
        let Some((base, implicit)) = &self.base else {
            return Some(());
        };
        let Some((_, var)) = &self.completion else {
            self.ty =
                Some(item.map_or_else(|| base.clone(), |i| signature.with_dimensions(base, i)));
            return Some(());
        };
        let in_header = header.is_some_and(|h| {
            h.text_range()
                .contains(self.port.syntax().text_range().start)
        });
        let unpacked = item.is_some_and(|i| i.unpacked_dimensions().next().is_some());
        if *implicit && !in_header && unpacked && asker != Asker::ConstantCall {
            // A task or a function elaboration lowers can take an unpacked
            // array, whose two declarations write the same dimensions.
            let Some(ty) = self.body_type.take() else {
                return Some(());
            };
            if let (Some(DataType::Array(port)), DataType::Array(var)) = (&self.declared, &ty) {
                if port.dims == var.dims && compatible_port_range(base, &var.element) {
                    self.ty = Some(ty);
                    return Some(());
                }
            }
            self.body_type = Some(ty);
        }
        if *implicit && !in_header && !unpacked {
            let Some(ty) = self.body_type.take() else {
                return Some(());
            };
            if ty == DataType::Error || *base == DataType::Error {
                return None;
            }
            if compatible_port_range(base, &ty) {
                self.ty = Some(if base.sign() == Some(Sign::Signed) {
                    ty.with_sign(Sign::Signed)
                } else {
                    ty
                });
                return Some(());
            }
        }
        signature.invalid_function_body(validate::declared_twice(
            var.name()?,
            name_range(var.syntax()),
        ));
        if asker == Asker::ConstantCall {
            return None;
        }
        // Elaboration reports the two declarations in its own words and
        // needs the types of the other arguments.
        self.ty.clone_from(&self.declared);
        Some(())
    }
}

struct FormalTypes<'a> {
    asker: Asker,
    formals: Vec<Formal<'a>>,
    by_name: BTreeMap<&'a str, usize>,
    header: Option<SyntaxNode>,
    /// Where the body first declares each name of the frame.
    declared: BTreeMap<String, TextSize>,
    /// The end of the last port declaration read from the body.
    reached: TextSize,
    /// The names of the body whose declarations wait to be read.
    held: HashSet<String>,
    /// The bindings of the frame where the walk stands, while a waiting
    /// declaration is read again among those of its own place.
    live: Option<Bindings>,
}

impl<'a> FormalTypes<'a> {
    /// On the heap: a call the body makes while its argument types are read
    /// resolves its own, and each level of that recursion holds one.
    fn new(function: &ast::FunctionDecl, ports: &'a [ast::TfPort], asker: Asker) -> Box<Self> {
        let mut formals: Vec<_> = ports
            .iter()
            .map(|port| Formal {
                port,
                base: None,
                completion: None,
                body_type: None,
                declared: None,
                ty: None,
                bound: None,
            })
            .collect();
        let by_name: BTreeMap<_, _> = ports
            .iter()
            .enumerate()
            .filter_map(|(i, p)| Some((identifier_key(p.name()?), i)))
            .collect();
        for item in function.items() {
            if let ast::Item::Var(decl) = ast::Item::from_node(item) {
                for var in decl.names() {
                    if let Some(i) = var.name().and_then(|n| by_name.get(identifier_key(n))) {
                        formals[*i]
                            .completion
                            .get_or_insert_with(|| (decl.clone(), var));
                    }
                }
            }
        }
        Box::new(Self {
            asker,
            formals,
            by_name,
            header: function.syntax().child_node(SyntaxKind::ARG_LIST),
            declared: BTreeMap::new(),
            reached: TextSize::default(),
            held: HashSet::new(),
            live: None,
        })
    }

    fn unresolved(&self) -> bool {
        self.formals
            .iter()
            .any(|f| f.port.name().is_some() && f.ty.is_none())
    }

    /// Read every direction the walk of the body has reached whose earlier
    /// arguments have their final types. A port written after a pending one
    /// can already be in scope when a declaration of the body needs it (IEEE
    /// 1800-2017 §13.4). A port that waited still reads the names declared
    /// above it alone, whatever the walk has bound since.
    fn read_ready(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        declaring: &dyn Resolver,
        frame: &mut Frame<'_>,
    ) -> Option<()> {
        let mut earlier = BTreeMap::new();
        let mut pending = HashSet::new();
        let mut previous = Some((DataType::logic(), true));
        for formal in &mut self.formals {
            let port = formal.port;
            let start = port.syntax().text_range().start;
            if self.header.is_none() && start >= self.reached {
                break;
            }
            let Some(name) = port.name().map(identifier_key) else {
                continue;
            };
            let item = port
                .syntax()
                .child_node(SyntaxKind::DECL_ITEM)
                .and_then(ast::DeclItem::cast);
            let names = if self.header.is_some() {
                SignatureNames::Arguments(&earlier)
            } else {
                SignatureNames::Body {
                    locals: frame.bindings.get_mut(),
                    above: Some((&self.declared, start)),
                    unread: None,
                }
            };
            let scope = SignatureScope {
                parent: declaring,
                names,
                values: None,
                // An argument gives its type alone. The frame of the body
                // holds no value but those of its parameters.
                constant_call: self.header.is_some(),
                default: None,
            };
            let mut signature = evaluator.in_scope(&scope);
            if formal.base.is_none() {
                // A name of a declaration that waits, above the port, is
                // waited for like an argument.
                if type_names(port.syntax(), item.as_ref()).any(|name| {
                    let key = identifier_key(&name);
                    pending.contains(key)
                        || self.held.contains(key)
                            && self.declared.get(key).is_some_and(|at| *at < start)
                }) {
                    previous = None;
                } else if let Some(base) = signature.port_base_type(port) {
                    previous = Some(base);
                }
                formal.base.clone_from(&previous);
            } else {
                previous.clone_from(&formal.base);
            }
            if self.asker != Asker::ConstantCall && formal.declared.is_none() {
                if let Some((base, _)) = &formal.base {
                    formal.declared = Some(item.as_ref().map_or_else(
                        || base.clone(),
                        |item| signature.with_dimensions(base, item),
                    ));
                }
            }
            if formal.ty.is_none() {
                formal.finish(
                    &mut signature,
                    self.header.as_ref(),
                    item.as_ref(),
                    self.asker,
                )?;
            }
            if formal.ty == Some(DataType::Error) {
                return None;
            }
            if formal.bound != Some(formal.ty.is_some()) {
                formal.bound = Some(formal.ty.is_some());
                frame.bind_argument_type(name, formal.ty.as_ref());
                self.declared.entry(name.to_owned()).or_insert(start);
            }
            if let Some(ty) = &formal.ty {
                earlier.insert(name.to_owned(), Binding::variable(ty.clone()));
            } else {
                pending.insert(name);
            }
        }
        Some(())
    }

    /// Whether the type of each port is known where the port stands: no
    /// declaration of the body completes it, and its type names no argument
    /// that waits for one.
    fn known_at_port(&self) -> Vec<bool> {
        let mut waiting = HashSet::new();
        let mut base_known = true;
        self.formals
            .iter()
            .map(|formal| {
                let port = formal.port.syntax();
                let item = port
                    .child_node(SyntaxKind::DECL_ITEM)
                    .and_then(ast::DeclItem::cast);
                let names_waiting = type_names(port, item.as_ref())
                    .any(|name| waiting.contains(identifier_key(&name)));
                // A comma continuation inherits the type before it.
                base_known = !names_waiting && (base_known || formal.port.direction().is_some());
                let known = base_known && formal.completion.is_none();
                if let Some(name) = formal.port.name().filter(|_| !known) {
                    waiting.insert(identifier_key(name));
                }
                known
            })
            .collect()
    }

    /// Reads the ports that can be read now and gives each argument that has
    /// its type to the frame. The ports are read where the walk stands, also
    /// while a waiting declaration is read again among the bindings of its
    /// own place.
    fn update_body_arguments(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        declaring: &dyn Resolver,
        frame: &mut Frame<'_>,
    ) -> Option<()> {
        match self.live.take() {
            Some(live) => {
                let place = frame.install(live);
                let read = self.read_ready(evaluator, declaring, frame);
                self.live = Some(frame.install(place));
                read?;
            }
            None => self.read_ready(evaluator, declaring, frame)?,
        }
        for (name, &i) in &self.by_name {
            if let Some(ty) = &self.formals[i].ty {
                if frame.declared(name) == Some(DataType::Error) {
                    frame.bind_argument_type(name, Some(ty));
                }
            }
        }
        Some(())
    }

    /// Group completions by the earliest body item at which the names in
    /// their types have the same meaning as at the written declaration.
    /// A type that needs another unfinished port stays at the declaration.
    fn completion_schedule(&self, items: &[SyntaxNode]) -> BTreeMap<usize, Vec<usize>> {
        let known = self.known_at_port();
        let mut declared = HashMap::new();
        let mut after_enum_range = 0;
        let mut schedule = BTreeMap::<usize, Vec<usize>>::new();
        for (position, item) in items.iter().enumerate() {
            for part in item.descendants() {
                if part.kind() == SyntaxKind::NAME {
                    if let Some(name) = part.first_token_text() {
                        declared.insert(identifier_key(name).to_owned(), position + 1);
                    }
                } else if ast::EnumName::cast(part).is_some_and(|member| member.range().is_some()) {
                    // An enum range declares names beyond its written identifier.
                    after_enum_range = position + 1;
                }
            }
            let ast::Item::Var(decl) = ast::Item::from_node(item.clone()) else {
                continue;
            };
            for var in decl.names() {
                let Some(&index) = var.name().and_then(|n| self.by_name.get(identifier_key(n)))
                else {
                    continue;
                };
                let mut after = 0;
                for name in type_names(decl.syntax(), Some(&var)) {
                    let key = identifier_key(&name);
                    if self.by_name.get(key).is_some_and(|&i| !known[i]) {
                        after = position + 1;
                        break;
                    }
                    after = after
                        .max(*declared.get(key).unwrap_or(&0))
                        .max(after_enum_range);
                }
                if after <= position {
                    schedule.entry(after).or_default().push(index);
                }
            }
        }
        schedule
    }

    /// Reads the body in order until every argument has its type. A
    /// declaration that reads an argument not complete yet, directly or
    /// through a declaration that waits the same way, is bound unread at its
    /// place, so that its names still hide the names around the function,
    /// and read when what it reads is complete, among the names declared
    /// above it (IEEE 1800-2017 §6.5, §13.4, §23.9). Once every argument has
    /// a type the call reads the body again in order, so nothing else has to
    /// be read here.
    ///
    /// A completion left waiting by a declaration that is in error for
    /// another reason, as `reg w [zz-1:0];` leaves `w`, ends the walk with
    /// that error alone, a circle the waiting declarations show being
    /// named still.
    fn read_body(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        function: &ast::FunctionDecl,
        declaring: &dyn Resolver,
        frame: &mut Frame<'_>,
    ) -> Option<()> {
        let reported = evaluator.diags.error_count();
        let items: Vec<_> = function.items().collect();
        let mut ahead = self.completion_schedule(&items);
        let mut waiting = Vec::new();
        for (position, item) in items.into_iter().enumerate() {
            if let Some(indices) = ahead.remove(&position) {
                if self.read_completions(evaluator, declaring, frame, &mut waiting, indices)? {
                    return Some(());
                }
            }
            if self.read_item(evaluator, declaring, frame, &mut waiting, &item)? {
                return Some(());
            }
        }
        if !self.unresolved() {
            return Some(());
        }
        self.report_incomplete(
            evaluator,
            function,
            &waiting,
            evaluator.diags.error_count() == reported,
        );
        None
    }

    /// Reads the completions scheduled before an item of the body: whether
    /// every argument has its type, `None` when the reading failed.
    fn read_completions(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        declaring: &dyn Resolver,
        frame: &mut Frame<'_>,
        waiting: &mut Vec<Waiting>,
        indices: Vec<usize>,
    ) -> Option<bool> {
        for index in indices {
            let pending = Pending::Completion(index);
            match self.read_declaration(evaluator, declaring, frame, &pending) {
                Read::Done => {}
                Read::Failed => return None,
                Read::Unread => self.wait(frame, waiting, pending),
            }
        }
        self.settled(evaluator, declaring, frame, waiting)
    }

    /// Reads one item of the body: whether every argument has its type,
    /// `None` when the reading failed. A completion read ahead of its
    /// declaration and still waiting is read when what it reads is complete.
    fn read_item(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        declaring: &dyn Resolver,
        frame: &mut Frame<'_>,
        waiting: &mut Vec<Waiting>,
        item: &SyntaxNode,
    ) -> Option<bool> {
        let start = item.text_range().start;
        if item.child_node(SyntaxKind::TF_PORT).is_some() {
            self.reached = item.text_range().end;
            if self.settled(evaluator, declaring, frame, waiting)? {
                return Some(true);
            }
        }
        let pending = match ast::Item::from_node(item.clone()) {
            ast::Item::Param(decl) => Pending::Parameters(decl),
            ast::Item::Typedef(decl) => Pending::Typedef(decl),
            ast::Item::Event(decl) => Pending::Event(decl),
            ast::Item::Var(decl) if self.waits_ahead(waiting, &decl) => return Some(false),
            ast::Item::Var(decl) => Pending::Variable(decl),
            _ => return Some(false),
        };
        frame.shadowed.push(Vec::new());
        let read = self.read_declaration(evaluator, declaring, frame, &pending);
        if read == Read::Unread {
            self.wait(frame, waiting, pending);
        }
        for (name, _) in frame.shadowed.pop().unwrap_or_default() {
            self.declared.entry(name).or_insert(start);
        }
        match read {
            Read::Done => Some(self.settled(evaluator, declaring, frame, waiting)?),
            Read::Failed => None,
            Read::Unread => Some(false),
        }
    }

    /// Reports the argument still incomplete when the walk of the body
    /// ended: the one whose completing declaration reads the type of an
    /// argument again, through the declarations that wait on what they read.
    fn report_incomplete(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        function: &ast::FunctionDecl,
        waiting: &[Waiting],
        unreported: bool,
    ) {
        let Some((name, at)) = self.circular(waiting, function, unreported) else {
            return;
        };
        evaluator.diags.error(
            at,
            format!(
                "the argument `{name}` of the {} is completed from a declaration that reads the \
                 type of `{name}` before it is complete",
                self.asker.subroutine()
            ),
        );
    }

    /// Reads a declaration into the frame. A reading that named something
    /// unread leaves no diagnostic and no binding: the declaration is read
    /// again once what it named is complete.
    fn read_declaration(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        declaring: &dyn Resolver,
        frame: &mut Frame<'_>,
        pending: &Pending,
    ) -> Read {
        frame.begin_read();
        let saved = std::mem::replace(&mut *evaluator.diags, Diagnostics::new());
        let read = self.read_into(evaluator, declaring, frame, pending);
        let diagnostics = std::mem::replace(&mut *evaluator.diags, saved);
        frame.end_read();
        if frame.read_unread() {
            frame.unbind();
            Read::Unread
        } else {
            evaluator.diags.extend(diagnostics);
            if read.is_some() {
                Read::Done
            } else {
                Read::Failed
            }
        }
    }

    /// [`Self::read_declaration`] among the bindings `scope`, which stand
    /// for the place of a waiting declaration: the names bound by the
    /// reading are moved into those of the frame.
    fn reread_declaration(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        declaring: &dyn Resolver,
        frame: &mut Frame<'_>,
        pending: &Pending,
        scope: BTreeMap<String, Local>,
    ) -> Read {
        self.live = Some(frame.install(scope));
        let read = self.read_declaration(evaluator, declaring, frame, pending);
        let scope = frame.install(self.live.take().unwrap_or_default());
        if read == Read::Done {
            frame.keep_bound(&scope);
        }
        read
    }

    fn read_into(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        declaring: &dyn Resolver,
        frame: &mut Frame<'_>,
        pending: &Pending,
    ) -> Option<()> {
        match pending {
            Pending::Completion(index) => self.read_completion(evaluator, declaring, frame, *index),
            Pending::Variable(decl) => self.read_variable(evaluator, declaring, frame, decl),
            Pending::Event(decl) => {
                // An event can supply a later port's type, including its
                // dimensions, but cannot complete an earlier direction.
                for item in event_items(decl) {
                    if let Some(name) = item.name() {
                        let ty = frame.read_declarations(evaluator, |inner| {
                            inner.with_dimensions(&DataType::Event, &item)
                        });
                        frame.bind_argument_type(name, Some(&ty));
                    }
                }
                Some(())
            }
            Pending::Parameters(decl) => frame
                .declare_parameters(evaluator, decl, FrameMode::CheckConstant)
                .ok(),
            Pending::Typedef(decl) => frame.declare_typedef(evaluator, decl).ok(),
        }
    }

    /// [`Self::read_into`] of the declaration that completes argument
    /// `index`: its type among the names declared above it in the body,
    /// then the arguments whose types that completes.
    fn read_completion(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        declaring: &dyn Resolver,
        frame: &mut Frame<'_>,
        index: usize,
    ) -> Option<()> {
        if self.formals[index].ty.is_some() {
            return Some(());
        }
        let (decl, var) = self.formals[index].completion.clone()?;
        let ty = frame.read_declarations(evaluator, |inner| {
            let base = inner.type_in(decl.syntax()).unwrap_or_else(DataType::logic);
            inner.with_dimensions(&base, &var)
        });
        if frame.read_unread() {
            return Some(());
        }
        self.formals[index].body_type = Some(ty);
        self.update_body_arguments(evaluator, declaring, frame)
    }

    /// [`Self::read_into`] of a variable declaration: the type of each name
    /// it declares, which completes an argument's type when the name is one.
    fn read_variable(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        declaring: &dyn Resolver,
        frame: &mut Frame<'_>,
        decl: &ast::VarDecl,
    ) -> Option<()> {
        let base = frame.variable_type(evaluator, decl)?;
        for var in decl.names() {
            let Some(name) = var.name().map(identifier_key) else {
                continue;
            };
            let ty = frame.read_declarations(evaluator, |inner| inner.with_dimensions(&base, &var));
            let Some(&index) = self.by_name.get(name) else {
                frame.bind_argument_type(name, Some(&ty));
                continue;
            };
            if frame.declared(name).is_none() {
                frame.bind_argument_type(name, Some(&ty));
            }
            if self.formals[index].ty.is_none() && !frame.read_unread() {
                self.formals[index].body_type = Some(ty);
                self.update_body_arguments(evaluator, declaring, frame)?;
            }
        }
        Some(())
    }

    /// Binds the names a waiting declaration declares as unread, at its
    /// place, and keeps the bindings of that place to read it again among.
    fn wait(&mut self, frame: &mut Frame<'_>, waiting: &mut Vec<Waiting>, pending: Pending) {
        let names: Vec<String> = match &pending {
            Pending::Completion(index) => self.formals[*index]
                .port
                .name()
                .map(identifier_key)
                .into_iter()
                .map(str::to_owned)
                .collect(),
            Pending::Variable(decl) => declared_names(decl.syntax()),
            Pending::Event(decl) => event_items(decl)
                .filter_map(|item| item.name().map(|name| identifier_key(name).to_owned()))
                .collect(),
            Pending::Parameters(decl) => declared_names(decl.syntax()),
            Pending::Typedef(decl) => declared_names(decl.syntax()),
        };
        let declared: Vec<_> = names
            .iter()
            .map(|name| frame.declared(name).is_some())
            .collect();
        for (name, declared) in names.iter().zip(declared) {
            if declared {
                continue;
            }
            let local = match &pending {
                Pending::Variable(_) | Pending::Event(_) => {
                    Local::Variable(Binding::variable(DataType::Error), None)
                }
                Pending::Typedef(_) => Local::ConstantOrType(Binding::Type(DataType::Error)),
                _ => Local::ConstantOrType(Binding::Value {
                    ty: DataType::Error,
                    value: None,
                }),
            };
            frame.bind(name, local);
        }
        self.held.extend(names.iter().cloned());
        waiting.push(Waiting {
            pending,
            declares: names,
            scope: frame.snapshot(),
            touched: frame.unread_names(),
            done: false,
        });
    }

    /// Reads again, in the order of the body, each declaration that waits
    /// and reads nothing unread now, until none more can be read.
    fn settle(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        declaring: &dyn Resolver,
        frame: &mut Frame<'_>,
        waiting: &mut [Waiting],
    ) -> Option<()> {
        let mut progress = true;
        while progress {
            progress = false;
            for record in waiting.iter_mut() {
                if record.done {
                    continue;
                }
                let scope = read_now(&record.scope, frame);
                let read =
                    self.reread_declaration(evaluator, declaring, frame, &record.pending, scope);
                record.touched = frame.unread_names();
                match read {
                    Read::Done => {
                        record.done = true;
                        for name in &record.declares {
                            self.held.remove(name);
                        }
                        progress = true;
                    }
                    Read::Failed => return None,
                    Read::Unread => {}
                }
            }
        }
        Some(())
    }

    /// [`Self::settle`] and read the ports, until neither gives the other
    /// more to read, then whether every argument has its type.
    fn settled(
        &mut self,
        evaluator: &mut Evaluator<'_>,
        declaring: &dyn Resolver,
        frame: &mut Frame<'_>,
        waiting: &mut [Waiting],
    ) -> Option<bool> {
        loop {
            self.settle(evaluator, declaring, frame, waiting)?;
            let typed = self.typed();
            self.update_body_arguments(evaluator, declaring, frame)?;
            if self.typed() == typed {
                return Some(!self.unresolved());
            }
        }
    }

    fn typed(&self) -> usize {
        self.formals.iter().filter(|f| f.ty.is_some()).count()
    }

    /// The name of an argument not complete whose completing declaration
    /// reads, through the declarations of the body that wait on what they
    /// read, the type of that argument again, and where its declaration is
    /// written. The first one in the order of the arguments when none reads
    /// itself and `unreported` holds, the walk of the body having reported
    /// no error: a circle through the type of a port is not among the
    /// declarations that wait, and is named so. An argument left incomplete
    /// by a declaration in error for another reason needs nothing after
    /// that error.
    fn circular(
        &self,
        waiting: &[Waiting],
        function: &ast::FunctionDecl,
        unreported: bool,
    ) -> Option<(&'a str, TextRange)> {
        let incomplete: Vec<_> = self
            .formals
            .iter()
            .enumerate()
            .filter(|(_, formal)| formal.ty.is_none())
            .filter_map(|(index, formal)| Some((index, formal.port.name()?)))
            .collect();
        let (index, name) = match incomplete
            .iter()
            .find(|(_, name)| self.reads_again(name, name, waiting))
        {
            Some(found) => found,
            None if unreported => incomplete.first()?,
            None => return None,
        };
        let at = self.formals[*index].completion.as_ref().map_or_else(
            || function.syntax().text_range(),
            |(decl, _)| decl.syntax().text_range(),
        );
        Some((*name, at))
    }

    /// Whether what the body declares as `name` reads the type of `target`,
    /// through the declarations that wait on what they read.
    fn reads_again(&self, name: &str, target: &str, waiting: &[Waiting]) -> bool {
        let target = identifier_key(target);
        let mut seen = HashSet::new();
        let mut stack = vec![identifier_key(name).to_owned()];
        while let Some(name) = stack.pop() {
            if !seen.insert(name.clone()) {
                continue;
            }
            for record in waiting
                .iter()
                .filter(|record| !record.done && record.declares.contains(&name))
            {
                if record.touched.iter().any(|read| read == target) {
                    return true;
                }
                stack.extend(record.touched.iter().cloned());
            }
        }
        false
    }

    /// Whether the declaration that completes an argument is read ahead of
    /// the declaration `decl` and still waits.
    fn waits_ahead(&self, waiting: &[Waiting], decl: &ast::VarDecl) -> bool {
        waiting.iter().any(|record| match &record.pending {
            Pending::Completion(index) if !record.done => self.formals[*index]
                .completion
                .as_ref()
                .is_some_and(|(ahead, _)| ahead.syntax() == decl.syntax()),
            _ => false,
        })
    }
}

/// What reading a declaration of the body ended in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Read {
    Done,
    /// It read a name not complete yet.
    Unread,
    /// It reported an error.
    Failed,
}

/// A declaration of the body, as [`FormalTypes::read_body`] reads it.
enum Pending {
    /// The declaration that completes an argument, read ahead of its place
    /// as [`FormalTypes::completion_schedule`] puts it.
    Completion(usize),
    /// A variable declaration at its place, one that completes an argument
    /// included.
    Variable(ast::VarDecl),
    Event(SyntaxNode),
    Parameters(ast::ParamDecl),
    Typedef(ast::TypedefDecl),
}

/// A declaration that waits for an argument to be completed.
struct Waiting {
    pending: Pending,
    /// The names it declares, as the body's own.
    declares: Vec<String>,
    /// The bindings of the frame at its place.
    scope: Bindings,
    /// The names not complete that its last reading read.
    touched: Vec<String>,
    done: bool,
}

type Bindings = BTreeMap<String, Local>;

/// The bindings of the place of a waiting declaration, with what was unread
/// there and is read now.
fn read_now(scope: &Bindings, frame: &Frame<'_>) -> Bindings {
    let mut scope = scope.clone();
    let live = frame.snapshot();
    for (name, local) in scope.iter_mut() {
        if unread(local) {
            if let Some(now) = live.get(name).filter(|now| !unread(now)) {
                *local = now.clone();
            }
        }
    }
    scope
}

fn event_items(decl: &SyntaxNode) -> impl Iterator<Item = ast::DeclItem> {
    decl.child_nodes(SyntaxKind::DECL_ITEM)
        .filter_map(ast::DeclItem::cast)
}

/// The names a declaration of the body declares, the members of an enum it
/// writes included, each by its key.
fn declared_names(node: &SyntaxNode) -> Vec<String> {
    let key = |name: &str| identifier_key(name).to_owned();
    let mut names: Vec<String> = Vec::new();
    if let Some(decl) = ast::VarDecl::cast(node.clone()) {
        names.extend(decl.names().iter().filter_map(|var| var.name().map(key)));
    } else if let Some(decl) = ast::ParamDecl::cast(node.clone()) {
        names.extend(
            decl.assignments()
                .filter_map(|assign| assign.name().map(key)),
        );
    } else if let Some(decl) = ast::TypedefDecl::cast(node.clone()) {
        names.extend(decl.name().map(key));
    }
    if let Some(enumeration) = declares_enum(node) {
        for member in enumeration.names() {
            let Some(written) = member.syntax().child_node(SyntaxKind::NAME) else {
                continue;
            };
            let expanded = match enum_member_names(written.text(), member.range()) {
                Ok(expanded) => expanded.collect::<Vec<_>>(),
                Err(_) => continue,
            };
            names.extend(expanded.iter().map(|name| identifier_key(name).to_owned()));
        }
    }
    names
}

/// References in the shared type and the unpacked dimensions of this
/// declarator. An initializer or a default is not part of the type.
fn type_names(node: &SyntaxNode, item: Option<&ast::DeclItem>) -> impl Iterator<Item = String> {
    let dimensions = item
        .cloned()
        .into_iter()
        .flat_map(|i| i.unpacked_dimensions());
    node.children()
        .filter(|part| {
            !matches!(
                part.kind(),
                SyntaxKind::DECL_ITEM
                    | SyntaxKind::EXPR
                    | SyntaxKind::ATTRIBUTE
                    | SyntaxKind::REJECTED_PORT_DEFAULT
            )
        })
        .chain(dimensions)
        .flat_map(|part| part.descendants())
        .filter(|node| node.kind() == SyntaxKind::PATH_NAME)
        .filter_map(|node| node.first_token_text().map(str::to_owned))
}

/// A non-ANSI port with an implicit data type can be completed by a
/// separate variable declaration. Its written packed bounds must agree
/// with those on the variable (IEEE 1364-2005 §10.3.1, §12.3.3).
fn compatible_port_range(port: &DataType, body: &DataType) -> bool {
    let DataType::Vector(port) = port else {
        return false;
    };
    port.dims.is_empty()
        || matches!(body, DataType::Vector(var) if var.element.width() == 1 && var.dims == port.dims)
}

impl Frame<'_> {
    /// A direction is visible at its declaration, including while waiting
    /// for the declaration that gives an argument its final type.
    fn bind_argument_type(&mut self, name: &str, ty: Option<&DataType>) {
        let ty = ty.cloned().unwrap_or(DataType::Error);
        self.bind(name, Local::Variable(Binding::variable(ty), None));
    }

    /// Keeps, for the read of a declaration that begins, the names it reads
    /// that are unread and the names it binds.
    fn begin_read(&self) {
        self.recording.set(true);
        self.unread.borrow_mut().clear();
        self.bound.borrow_mut().clear();
    }

    fn end_read(&self) {
        self.recording.set(false);
    }

    /// Whether the read since [`Self::begin_read`] named something unread.
    fn read_unread(&self) -> bool {
        !self.unread.borrow().is_empty()
    }

    fn unread_names(&self) -> Vec<String> {
        self.unread.borrow().clone()
    }

    /// Puts back every name the read since [`Self::begin_read`] bound.
    fn unbind(&self) {
        let mut bindings = self.bindings.borrow_mut();
        for (name, previous) in self.bound.borrow_mut().drain(..).rev() {
            match previous {
                Some(local) => {
                    bindings.insert(name, local);
                }
                None => {
                    bindings.remove(&name);
                }
            }
        }
    }

    /// Moves into the bindings of the frame, from `scope`, every name the
    /// read since [`Self::begin_read`] bound.
    fn keep_bound(&self, scope: &Bindings) {
        let mut bindings = self.bindings.borrow_mut();
        for (name, _) in self.bound.borrow_mut().drain(..) {
            if let Some(local) = scope.get(&name) {
                bindings.insert(name, local.clone());
            }
        }
    }

    fn snapshot(&self) -> Bindings {
        self.bindings.borrow().clone()
    }

    /// Puts `scope` in place of the bindings of the frame, and gives those
    /// it replaces.
    fn install(&self, scope: Bindings) -> Bindings {
        std::mem::replace(&mut *self.bindings.borrow_mut(), scope)
    }
}
