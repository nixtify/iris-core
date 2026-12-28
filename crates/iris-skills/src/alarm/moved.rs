//! An alarm that should ring at another time. The clock app only takes new ones, so the old one is still there.

use super::clock;
use iris_core::time::{Clock, Scan, TimeExpr};
use iris_core::{Cx, Reply};
use serde::{Deserialize, Serialize};

/// What was said about the alarm there is; kept while Iris asks for the new time.
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Moved {
    moves: bool,
    /// The time it rings at, when it was named.
    from: Option<Clock>,
}

impl Moved {
    pub(super) fn heard(cx: &Cx, found: &Scan) -> Moved {
        let before: Moved = serde_json::from_value(cx.state["moved"].clone()).unwrap_or_default();
        if before.moves {
            return before;
        }
        // "um 7 um eine Stunde": the time in it is the old one
        let from = found.moved_from.or(found.expr.clock.filter(|_| found.moved_by));
        let moves = from.is_some() || cx.expr("moves").is_some_and(|re| re.is_match(&cx.utt.norm));
        Moved { moves, from }
    }

    /// `reply` to setting the new alarm at `to`, and that the old one rings as well.
    pub(super) fn old_stays(&self, cx: &Cx, reply: Reply, to: &TimeExpr) -> Reply {
        if reply.error.is_some() || !self.moves {
            return reply;
        }
        // "from 7 to 8 pm" leaves open which 7
        let from = self.from.filter(|old| old.exact || (to.clock.is_some_and(|new| !new.exact) && to.period.is_none()));
        let still = match from {
            Some(old) => cx.msg("old_stays_at", &[("time", &clock(cx, old.hour, old.minute))]),
            None => cx.msg("old_stays", &[]),
        };
        Reply { text: format!("{} {still}", reply.text), ..reply }
    }
}
