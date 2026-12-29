//! `$nochange` (IEEE 1800 §31.4.6): a data event at `d` is a violation when
//! `leading - start < d < trailing + end`, where `leading` is the edge of the
//! reference event and `trailing` the next opposite one, and `start` and
//! `end` are the two offsets.

use super::Violation;
use crate::design::TimingCheckKind;

/// The level that follows a leading edge, and its trailing edge if it has
/// happened.
pub(super) type Level = (u64, Option<u64>);

/// `levels` and `data` are in time order, and no event is later than
/// `horizon`. A violation is reported at the first time at which it is
/// certain: not before the data event, the leading edge and, for a negative
/// end offset, the time that offset before which the level had not ended.
pub(super) fn run(
    levels: &[Level],
    data: &[u64],
    [start, end]: [i128; 2],
    horizon: u64,
    found: &mut Vec<Violation>,
) {
    for &time in data {
        // The trailing edge has to come after this.
        let needed = i128::from(time) - end;
        let first = levels.partition_point(|&(_, trailing)| {
            trailing.is_some_and(|trailing| i128::from(trailing) <= needed)
        });
        let Some(&(leading, trailing)) = levels.get(first) else {
            continue;
        };
        if i128::from(leading) - start >= i128::from(time)
            || (trailing.is_none() && needed > i128::from(horizon))
        {
            continue;
        }
        let certain = i128::from(time.max(leading)).max(needed);
        found.push(Violation {
            time: u64::try_from(certain).unwrap_or(u64::MAX),
            timestamp: time.min(leading),
            window: TimingCheckKind::NoChange,
        });
    }
}
