//! The constants of the specify blocks, read again with specparams an
//! annotator changes (IEEE 1364-2001 §16.2.3).
//!
//! A [`Design`](crate::design::Design) holds no syntax. It keeps the parsed
//! sources and where each specify constant and specparam of the body of a
//! module stands in the hierarchy. [`Reevaluation`] builds that hierarchy
//! again and reads a constant through the reader elaboration used, at the
//! same selection of `min:typ:max`.

use std::collections::HashMap;
use std::sync::Arc;

use iapyx_syntax::{SyntaxKind, SyntaxNode, TextRange};

use super::{plan, SourceFile};
use crate::design::{Const, Design, ExprId, ObjectId};
use crate::typing::scope::DelayCorner;

/// The sources of an elaboration, which a design keeps to build the
/// hierarchy of its specify constants again.
#[derive(Clone)]
pub(crate) struct Replay(Arc<(Vec<SourceFile>, Option<String>)>);

impl Replay {
    pub(super) fn new(files: Vec<SourceFile>, top: Option<&str>) -> Self {
        Replay(Arc::new((files, top.map(str::to_owned))))
    }
}

impl std::fmt::Debug for Replay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Replay").finish_non_exhaustive()
    }
}

impl PartialEq for Replay {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// Where a specify constant stands: the scope of the hierarchy that reads it
/// and its node in the file of that scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ConstantPlace {
    pub scope: usize,
    pub range: TextRange,
    pub kind: SyntaxKind,
}

/// Where a specparam is declared: its scope of the hierarchy and its index
/// among the specparams there.
pub(crate) type SpecparamPlace = (usize, usize);

/// The specify constants of a design with some specparams given new values.
pub(crate) struct Reevaluation<'d> {
    design: &'d Design,
    plan: plan::Plan,
    corner: DelayCorner,
    annotated: HashMap<SpecparamPlace, plan::Value>,
}

impl<'d> Reevaluation<'d> {
    /// `None` for a design that keeps no sources.
    pub fn new(design: &'d Design, corner: DelayCorner) -> Option<Self> {
        let (files, top) = &*design.specify_facts().replay.as_ref()?.0;
        Some(Reevaluation {
            design,
            plan: plan::build(files.clone(), top.as_deref()),
            corner,
            annotated: HashMap::new(),
        })
    }

    /// Gives a specparam a new value, in the time unit of its module. It is
    /// a real when `real` is set and otherwise an integer; the range the
    /// specparam declares, if any, converts it.
    pub fn annotate(&mut self, object: ObjectId, units: f64, real: bool) {
        let Some(&place) = self.design.specify_facts().specparam_places.get(&object) else {
            return;
        };
        let whole = units.fract() == 0.0 && units.abs() <= i64::MAX as f64;
        let value = if !real && whole {
            plan::Value::integer(units as i128)
        } else {
            plan::Value::Real(units)
        };
        self.annotated.insert(place, value);
    }

    /// The value of a constant of a specify block; `None` where it has none.
    pub fn constant(&self, expr: ExprId) -> Option<Const> {
        let place = self.design.specify_facts().constant_places.get(&expr)?;
        let file = self.plan.scopes.get(place.scope)?.file;
        let root = self.plan.files.get(file)?.parse.syntax();
        let node = node_at(root, place)?;
        let read = plan::expression_annotated(
            &self.plan,
            place.scope,
            &node,
            &self.annotated,
            self.corner,
        );
        if !read.diagnostics.is_empty() {
            return None;
        }
        super::constant(&read.value)
    }

    /// The value a specparam has from its declaration, read with the
    /// annotated values of the specparams it names.
    pub fn specparam(&self, object: ObjectId) -> Option<Const> {
        let &(scope, index) = self.design.specify_facts().specparam_places.get(&object)?;
        let value =
            plan::specparam_annotated(&self.plan, scope, index, &self.annotated, self.corner)?;
        super::constant(&value)
    }
}

fn node_at(root: SyntaxNode, place: &ConstantPlace) -> Option<SyntaxNode> {
    let mut node = root;
    loop {
        if node.text_range() == place.range && node.kind() == place.kind {
            return Some(node);
        }
        node = node.children().find(|child| {
            child.text_range().start <= place.range.start
                && place.range.end <= child.text_range().end
        })?;
    }
}
