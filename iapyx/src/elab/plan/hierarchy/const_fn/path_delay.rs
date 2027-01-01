//! Resolve parameters and specparam initializers in the same instance and
//! at the same min:typ:max corner as the specify block constant that reads
//! them (IEEE 1800 §11.11, §30.5). The hierarchy already holds the typical
//! values.

use super::{
    array_source_in, binding, definition, in_width, loc, read, type_read, written_dimension,
    written_type, ExpressionResult, Scopes,
};
use crate::design::{Code, Diagnostic, Section};
use crate::elab::plan::param::{self, Expressions, Read};
use crate::elab::plan::{ScopeId, Value};
use crate::typing::data_type::{ArrayDimension, DataType};
use crate::typing::scope::{Binding, DelayCorner};
use iapyx_syntax::SyntaxNode;
use std::cell::RefCell;
use std::collections::HashMap;

/// A constant of the hierarchy, by its scope and its index there.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Constant {
    Parameter(ScopeId, usize),
    Specparam(ScopeId, usize),
}

pub(super) struct PathDelay<'v> {
    /// The specparams an annotator gave new values.
    annotated: Option<&'v HashMap<(ScopeId, usize), Value>>,
    pub(super) corner: DelayCorner,
    pub(super) diagnostics: RefCell<Vec<Diagnostic>>,
    // A pending entry breaks recursive reads. Completed entries let several
    // references to one initializer share its conversion and diagnostics.
    bindings: RefCell<HashMap<Constant, Option<Binding>>>,
}

impl<'v> PathDelay<'v> {
    pub(super) fn annotated(
        corner: DelayCorner,
        annotated: &'v HashMap<(ScopeId, usize), Value>,
    ) -> Self {
        Self {
            annotated: Some(annotated),
            ..Self::new(corner)
        }
    }

    pub(super) fn new(corner: DelayCorner) -> Self {
        Self {
            annotated: None,
            corner,
            diagnostics: RefCell::default(),
            bindings: RefCell::default(),
        }
    }

    /// The parameter at the corner, from the expression that gives it its
    /// value: its default, or the override of an instantiation or of a
    /// `defparam`, read where that is written. A type parameter has no
    /// corner, and one without a value has a diagnostic already.
    pub(super) fn parameter(
        &self,
        scopes: Scopes<'_, '_>,
        id: ScopeId,
        index: usize,
    ) -> Option<Binding> {
        let param = &scopes.plan.scopes[id].params[index];
        let source = match (&param.value, &param.source) {
            (Value::Error | Value::Type(_), _) | (_, None) => return param.binding(),
            (_, Some(source)) => source,
        };
        self.once(Constant::Parameter(id, index), || {
            let mut cx = self.initializer(scopes, source.scope, false);
            let of = (param.name.as_str(), module_name(scopes, id));
            let (value, inferred) = if source.defparam {
                match param::evaluate_defparam(&mut cx, &source.expr, &param.ty, of) {
                    (Value::Error, _) => return None,
                    (value, inferred) => (
                        param::convert(&mut cx, value, &param.ty, &source.expr),
                        inferred,
                    ),
                }
            } else {
                param::evaluate(&mut cx, &source.expr, &param.ty, of)
            };
            binding(&value, &param.ty.clone().with_value(inferred))
        })
    }

    pub(super) fn specparam(
        &self,
        scopes: Scopes<'_, '_>,
        id: ScopeId,
        index: usize,
    ) -> Option<Binding> {
        let specparam = &scopes.plan.scopes[id].specparams[index];
        let initializer = specparam.declared.default.as_ref()?;
        if let Some(value) = self.annotated.and_then(|found| found.get(&(id, index))) {
            return self.once(Constant::Specparam(id, index), || {
                let mut cx = self.initializer(scopes, id, true);
                let value = param::convert(&mut cx, value.clone(), &specparam.ty, initializer);
                binding(&value, &specparam.ty.clone().with_value(None))
            });
        }
        if matches!(specparam.value, Value::Error) {
            return None; // The declaration already has a diagnostic.
        }
        self.once(Constant::Specparam(id, index), || {
            let mut cx = self.initializer(scopes, id, true);
            let of = (specparam.name.as_str(), module_name(scopes, id));
            let (value, inferred) = param::evaluate(&mut cx, initializer, &specparam.ty, of);
            binding(&value, &specparam.ty.clone().with_value(inferred))
        })
    }

    /// What `read` gives the first time the constant is read at the corner.
    fn once(&self, constant: Constant, read: impl FnOnce() -> Option<Binding>) -> Option<Binding> {
        if let Some(cached) = self.bindings.borrow().get(&constant) {
            return cached.clone();
        }
        self.bindings.borrow_mut().insert(constant, None);
        let found = read();
        self.bindings.borrow_mut().insert(constant, found.clone());
        found
    }

    /// The reader of an initializer that stands in the scope `id`. Only that
    /// of a specparam reads the value of a specparam (IEEE 1800 §6.20.5).
    fn initializer<'a, 'b>(
        &'a self,
        scopes: Scopes<'a, 'b>,
        id: ScopeId,
        allow_specparam_values: bool,
    ) -> Initializer<'a, 'b> {
        Initializer {
            scopes: Scopes {
                site_declaration: &|_| None,
                reference: None,
                read_at: None,
                allow_specparam_values,
                ..scopes
            },
            id,
            diagnostics: &self.diagnostics,
        }
    }
}

/// The module a message for a value of the scope `id` names.
fn module_name<'a>(scopes: Scopes<'a, '_>, id: ScopeId) -> &'a str {
    let scope = &scopes.plan.scopes[id];
    definition(scopes.plan, scope)
        .map(|def| &scopes.plan.definitions[def].name)
        .unwrap_or(&scope.name)
}

/// Use the same width context and assignment conversion as the hierarchy
/// used for the typical value, including for a ranged specparam alias.
struct Initializer<'a, 'b> {
    scopes: Scopes<'a, 'b>,
    id: ScopeId,
    diagnostics: &'a RefCell<Vec<Diagnostic>>,
}

impl Initializer<'_, '_> {
    fn record(&self, result: ExpressionResult) -> Read {
        self.diagnostics.borrow_mut().extend(result.diagnostics);
        Read {
            value: result.value,
            ty: result.ty,
        }
    }
}

impl Expressions for Initializer<'_, '_> {
    fn expression(&mut self, node: &SyntaxNode, target: Option<&DataType>) -> Read {
        self.record(read(self.scopes, self.id, node, target))
    }

    fn written_type(&mut self, node: &SyntaxNode) -> Option<DataType> {
        let read = type_read(self.scopes, self.id, node, |evaluator| {
            written_type(evaluator, node)
        });
        self.diagnostics.borrow_mut().extend(read.diagnostics);
        read.found
    }

    fn unpacked_dimension(&mut self, node: &SyntaxNode) -> Option<ArrayDimension> {
        let read = type_read(self.scopes, self.id, node, |evaluator| {
            written_dimension(evaluator, node)
        });
        self.diagnostics.borrow_mut().extend(read.diagnostics);
        read.found
    }

    fn expression_in_width(&mut self, node: &SyntaxNode, width: Option<u32>) -> Read {
        self.record(in_width(self.scopes, self.id, node, width))
    }

    fn array_source(&mut self, node: &SyntaxNode) -> Read {
        self.record(array_source_in(self.scopes, self.id, node))
    }

    fn lookup_at(&mut self, name: &str, at: &SyntaxNode) -> Option<Value> {
        self.scopes
            .resolve(self.id, name, at)
            .unwrap_or_else(|diagnostic| {
                self.diagnostics.borrow_mut().push(diagnostic);
                Some(Value::Error)
            })
    }

    fn report(&mut self, node: &SyntaxNode, message: String) {
        let file = self.scopes.plan.scopes[self.id].file;
        self.diagnostics.borrow_mut().push(Diagnostic::error(
            Code::Path,
            loc(file, node.text_range()),
            message,
        ));
    }

    fn unsupported_type(&mut self, node: &SyntaxNode, what: &str) {
        let file = self.scopes.plan.scopes[self.id].file;
        self.diagnostics.borrow_mut().push(
            Diagnostic::error(
                Code::Unsupported,
                loc(file, node.text_range()),
                format!("not supported yet: {what}"),
            )
            .in_section(Section::Parameters),
        );
    }

    fn unsupported_typedef(&mut self, node: &SyntaxNode, what: &str) {
        let file = self.scopes.plan.scopes[self.id].file;
        self.diagnostics.borrow_mut().push(
            Diagnostic::error(
                Code::Unsupported,
                loc(file, node.text_range()),
                format!("not supported yet: {what}"),
            )
            .in_section(Section::AggregateTypes),
        );
    }
}
