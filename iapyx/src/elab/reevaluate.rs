//! The specify constants and hierarchy used to evaluate SDF label changes
//! (IEEE 1364-2001 §16.2.3). Only the SDF elaboration retains syntax.

use std::collections::HashMap;
use std::ops::Deref;

use iapyx_syntax::SyntaxNode;
use iapyx_value::{Sign, Vec4};

use super::{lower, plan, Elaborated, SourceFile};
use crate::design::{Const, ExprId, ObjectId};
use crate::typing::scope::DelayCorner;
use crate::typing::value::{convert_bits, signed_i128};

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

/// A time in a module's unit: exact when it is a whole number of units.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Amount {
    Whole(i128),
    Fraction(f64),
}

impl Amount {
    pub fn real(self) -> f64 {
        match self {
            Amount::Whole(units) => units as f64,
            Amount::Fraction(units) => units,
        }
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

    /// Replaces a specparam with the annotated time in its module's unit,
    /// with the width and sign elaboration gave an integral specparam. A
    /// failed increment overrides the initializer with an unknown value.
    /// Returns whether a whole amount fits a width no range declares.
    pub fn annotate(&mut self, object: ObjectId, amount: Option<Amount>) -> Option<bool> {
        let &place = self.input.sites.specparams.get(&object)?;
        let declared = self
            .input
            .design
            .specify_facts()
            .specparam_values
            .get(&object)
            .and_then(|values| values[self.corner as usize].as_ref());
        let mut fits = true;
        let value = match (amount, declared) {
            (None, _) => plan::Value::Error,
            (Some(Amount::Fraction(units)), _) => plan::Value::Real(units),
            (Some(Amount::Whole(units)), Some(Const::Real(_) | Const::Time { .. })) => {
                plan::Value::Real(units as f64)
            }
            (Some(Amount::Whole(units)), Some(Const::Int { value, signed })) => {
                let sign = if *signed {
                    Sign::Signed
                } else {
                    Sign::Unsigned
                };
                let written = Vec4::from_u128(128, units as u128);
                let bits = convert_bits(&written, value.width(), Sign::Signed, false);
                fits = if *signed {
                    signed_i128(&bits) == Some(units)
                } else {
                    bits.to_u128()
                        .is_some_and(|held| u128::try_from(units) == Ok(held))
                };
                // A declared range truncates as an assignment to it does.
                fits |= self.input.plan.scopes[place.0].specparams[place.1]
                    .ty
                    .width()
                    .is_some();
                plan::Value::Int(bits, sign)
            }
            (Some(Amount::Whole(units)), _) => plan::Value::integer(units),
        };
        self.annotated.insert(place, value);
        Some(fits)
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
