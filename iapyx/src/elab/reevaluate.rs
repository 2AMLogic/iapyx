//! The specify constants and hierarchy used to evaluate SDF label changes
//! (IEEE 1364-2001 §16.2.3). Only the SDF elaboration retains syntax.

use std::collections::HashMap;
use std::ops::Deref;

use iapyx_syntax::SyntaxNode;

use super::{lower, plan, Elaborated, SourceFile};
use crate::design::{Const, ExprId, ObjectId};
use crate::typing::scope::DelayCorner;

type SpecparamPlace = (plan::ScopeId, usize);

/// Recorded as lowering assigns the corresponding design IDs.
#[derive(Default)]
pub(super) struct SpecifySites {
    pub constants: HashMap<ExprId, (plan::ScopeId, SyntaxNode)>,
    pub specparams: HashMap<ObjectId, SpecparamPlace>,
}

/// An elaboration prepared for [SDF annotation](crate::sdf::annotate()).
/// Borrows as an ordinary elaboration for access to the design and diagnostics.
pub struct SdfElaboration {
    elaborated: Elaborated,
    plan: plan::Plan,
    sites: SpecifySites,
}

impl Deref for SdfElaboration {
    type Target = Elaborated;

    fn deref(&self) -> &Elaborated {
        &self.elaborated
    }
}

impl SdfElaboration {
    /// Releases the annotation inputs and returns the syntax-free design
    /// and its diagnostics.
    pub fn into_elaborated(self) -> Elaborated {
        self.elaborated
    }
}

/// Elaborates the same roots as [`super::elaborate`] and keeps the hierarchy
/// alongside the design for one or more calls to [`crate::sdf::annotate()`].
pub fn elaborate_for_sdf(files: Vec<SourceFile>, top: Option<&str>) -> SdfElaboration {
    let plan = plan::build(files, top);
    let mut sites = SpecifySites::default();
    let elaborated = lower(&plan, Some(&mut sites)).0;
    SdfElaboration {
        elaborated,
        plan,
        sites,
    }
}

/// One annotation's overrides. Several files or corners can use the same
/// elaboration without sharing label values.
pub(crate) struct Reevaluation<'a> {
    input: &'a SdfElaboration,
    corner: DelayCorner,
    annotated: HashMap<SpecparamPlace, plan::Value>,
}

impl<'a> Reevaluation<'a> {
    pub fn new(input: &'a SdfElaboration, corner: DelayCorner) -> Self {
        Self {
            input,
            corner,
            annotated: HashMap::new(),
        }
    }

    /// Replaces a specparam with the annotated time in its module's unit.
    /// A failed increment overrides the initializer with an unknown value.
    pub fn annotate(&mut self, object: ObjectId, units: Option<f64>) -> Option<()> {
        let &place = self.input.sites.specparams.get(&object)?;
        let real = self
            .input
            .design
            .specify_facts()
            .specparam_values
            .get(&object)
            .is_some_and(|values| {
                matches!(
                    values[self.corner as usize],
                    Some(Const::Real(_) | Const::Time { .. })
                )
            });
        let value = match units {
            Some(units) if !real && units.fract() == 0.0 && units.abs() <= i64::MAX as f64 => {
                plan::Value::integer(units as i128)
            }
            Some(units) => plan::Value::Real(units),
            None => plan::Value::Error,
        };
        self.annotated.insert(place, value);
        Some(())
    }

    pub fn constant(&self, expr: ExprId) -> Option<Const> {
        let (scope, node) = self.input.sites.constants.get(&expr)?;
        let read = plan::expression_annotated(
            &self.input.plan,
            *scope,
            node,
            &self.annotated,
            self.corner,
        );
        if !read.diagnostics.is_empty() {
            return None;
        }
        super::constant(&read.value)
    }

    pub fn specparam(&self, object: ObjectId) -> Option<Const> {
        let &(scope, index) = self.input.sites.specparams.get(&object)?;
        let value = plan::specparam_annotated(
            &self.input.plan,
            scope,
            index,
            &self.annotated,
            self.corner,
        )?;
        super::constant(&value)
    }
}
