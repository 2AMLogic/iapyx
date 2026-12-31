//! The statements of one kind a design holds, as text, shared by the
//! elaboration tests and their differential.

use iapyx::design::{Design, StmtId, StmtKind, TimingControl};

/// Every `wait_order` the design holds, as text, sorted.
pub fn wait_orders(design: &Design) -> Vec<String> {
    let mut held: Vec<String> = (0..design.stmts().len())
        .filter_map(|at| {
            let id = StmtId::from(at as u32);
            matches!(design.stmt(id).kind, StmtKind::WaitOrder { .. }).then(|| design.stmt_text(id))
        })
        .collect();
    held.sort();
    held
}

/// Every cycle delay that is a statement, as text, sorted.
pub fn cycle_delays(design: &Design) -> Vec<String> {
    let mut held: Vec<String> = (0..design.stmts().len())
        .filter_map(|at| {
            let id = StmtId::from(at as u32);
            matches!(design.stmt(id).kind, StmtKind::CycleDelay { .. })
                .then(|| design.stmt_text(id))
        })
        .collect();
    held.sort();
    held
}

/// Every assignment whose timing control is a cycle delay, as text, sorted.
pub fn cycle_drives(design: &Design) -> Vec<String> {
    let mut held: Vec<String> = (0..design.stmts().len())
        .filter_map(|at| {
            let id = StmtId::from(at as u32);
            matches!(
                &design.stmt(id).kind,
                StmtKind::Assign {
                    control: Some(TimingControl::Cycle(_)),
                    ..
                }
            )
            .then(|| design.stmt_text(id))
        })
        .collect();
    held.sort();
    held
}
