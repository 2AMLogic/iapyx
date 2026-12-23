//! Resolve specparam initializers in the same instance and at the same
//! min:typ:max corner as the path delay that reads them (IEEE 1800 §11.11,
//! §30.5). The hierarchy already holds the typical values.

use super::{binding, definition, in_width, loc, read, Evaluation, ExpressionResult, Scopes};
use crate::design::{Code, Diagnostic, Section};
use crate::elab::plan::param::{self, Expressions, Read};
use crate::elab::plan::{ScopeId, Value};
use crate::typing::scope::{Binding, DelayCorner};
use crate::typing::DataType;
use iapyx_syntax::SyntaxNode;
use std::cell::RefCell;
use std::collections::HashMap;

pub(super) struct PathDelay {
    pub(super) corner: DelayCorner,
    pub(super) diagnostics: RefCell<Vec<Diagnostic>>,
    // A pending entry breaks recursive reads. Completed entries let several
    // references to one initializer share its conversion and diagnostics.
    bindings: RefCell<HashMap<(ScopeId, usize), Option<Binding>>>,
}

impl PathDelay {
    pub(super) fn new(corner: DelayCorner) -> Self {
        Self {
            corner,
            diagnostics: RefCell::default(),
            bindings: RefCell::default(),
        }
    }

    pub(super) fn specparam(
        &self,
        scopes: Scopes<'_, '_>,
        id: ScopeId,
        index: usize,
    ) -> Option<Binding> {
        let scope = &scopes.plan.scopes[id];
        let specparam = &scope.specparams[index];
        let initializer = specparam.declared.default.as_ref()?;
        if matches!(specparam.value, Value::Error) {
            return None; // The declaration already has a diagnostic.
        }
        if let Some(cached) = self.bindings.borrow().get(&(id, index)) {
            return cached.clone();
        }
        self.bindings.borrow_mut().insert((id, index), None);
        let mut cx = Initializer {
            scopes: Scopes {
                site_declaration: &|_| None,
                reference: None,
                read_at: None,
                allow_specparam_values: true,
                ..scopes
            },
            id,
            diagnostics: &self.diagnostics,
        };
        let module = definition(scopes.plan, scope)
            .map(|def| &scopes.plan.definitions[def].name)
            .unwrap_or(&scope.name);
        let (value, two_state) = param::evaluate(
            &mut cx,
            initializer,
            &specparam.ty,
            (&specparam.name, module),
        );
        let found = binding(&value, &specparam.ty.clone().with_value(two_state));
        self.bindings
            .borrow_mut()
            .insert((id, index), found.clone());
        found
    }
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
            two_state: result.two_state,
        }
    }
}

impl Expressions for Initializer<'_, '_> {
    fn expression(&mut self, node: &SyntaxNode, target: Option<&DataType>) -> Read {
        self.record(read(self.scopes, self.id, node, target))
    }

    fn expression_in_width(&mut self, node: &SyntaxNode, width: Option<u32>) -> Read {
        self.record(in_width(self.scopes, self.id, node, width))
    }

    fn lookup(&mut self, name: &str) -> Option<Value> {
        self.scopes.resolve(self.id, name, &Evaluation::default())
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
}
