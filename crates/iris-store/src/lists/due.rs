//! When something is due for a person who may be in another zone.

use super::content::{Due, DueTime};
use super::item::Item;
use jiff::civil::{Date, DateTime, Time};
use jiff::tz::TimeZone;
use jiff::{Timestamp, Zoned};

/// The day and the time something is due for a person in `zone`. No time comes after every time.
pub(super) fn moment(due: &Due, zone: &TimeZone) -> Option<(Date, bool, Time)> {
    let date: Date = due.date.parse().ok()?;
    let Some(at) = &due.time else { return Some((date, true, Time::midnight())) };
    let (written, moment) = at_time(date, at)?;
    let here = moment.map_or(written, |moment| moment.with_time_zone(zone.clone()).datetime());
    Some((here.date(), false, here.time()))
}

/// Whether something that is not done should have been by `now`. What is due at a time is late right after it, what is
/// due on a day only when that day is over where the person is.
pub(super) fn overdue(completed_at: Option<i64>, due: Option<&Due>, zone: &TimeZone, now: Timestamp) -> bool {
    let late = |due: &Due| {
        let here = now.to_zoned(zone.clone()).datetime();
        let date: Date = due.date.parse().ok()?;
        Some(match &due.time {
            None => date < here.date(),
            // as moments, because in autumn one hour comes twice
            Some(at) => match at_time(date, at)? {
                (_, Some(moment)) => moment.timestamp() < now,
                (written, None) => written < here,
            },
        })
    };
    completed_at.is_none() && due.and_then(late).unwrap_or(false)
}

/// Whether an item is open and should have been done by `now`, for a person in `zone`.
pub fn is_overdue(item: &Item, zone: &TimeZone, now: Timestamp) -> bool {
    overdue(item.completed_at, item.content.due.as_ref(), zone, now)
}

/// A time on a day as it was written, and the moment that is in its own zone. A zone this device does not know has none:
/// then the time as it was written is the best there is.
fn at_time(date: Date, at: &DueTime) -> Option<(DateTime, Option<Zoned>)> {
    let written = date.to_datetime(at.time.parse().ok()?);
    Some((written, TimeZone::get(&at.zone).and_then(|zone| written.to_zoned(zone)).ok()))
}
