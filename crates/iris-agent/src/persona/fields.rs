//! Reads one table of a pack field by field. Each is taken once; what is left at the end is no field of a pack. A mistake
//! does not stop the reading, so that all of them can be named together.

use super::fault::{Fault, Place, Problem};
use toml::{Table, Value};

pub(super) struct Fields {
    table: Table,
    pub at: Place,
    pub faults: Vec<Fault>,
}

/// What a field may hold.
pub(super) trait Kind: Sized {
    const NAME: &'static str;
    fn from(value: Value) -> Option<Self>;
}

impl Kind for String {
    const NAME: &'static str = "text";
    fn from(value: Value) -> Option<Self> {
        if let Value::String(s) = value { Some(s) } else { None }
    }
}

impl Kind for usize {
    const NAME: &'static str = "number";
    fn from(value: Value) -> Option<Self> {
        value.as_integer().and_then(|n| n.try_into().ok())
    }
}

impl Kind for bool {
    const NAME: &'static str = "switch";
    fn from(value: Value) -> Option<Self> {
        value.as_bool()
    }
}

impl Kind for Table {
    const NAME: &'static str = "table";
    fn from(value: Value) -> Option<Self> {
        if let Value::Table(t) = value { Some(t) } else { None }
    }
}

impl<T: Kind> Kind for Vec<T> {
    const NAME: &'static str = "list";
    fn from(value: Value) -> Option<Self> {
        if let Value::Array(all) = value { all.into_iter().map(T::from).collect() } else { None }
    }
}

impl Fields {
    pub fn new(table: Table, at: Place) -> Self {
        Self { table, at, faults: Vec::new() }
    }

    /// The field, when it is there and of its kind.
    pub fn optional<T: Kind>(&mut self, field: &str) -> Option<T> {
        let read = T::from(self.table.remove(field)?);
        if read.is_none() {
            self.fault(field, Problem::Kind { expected: T::NAME });
        }
        read
    }

    /// The same for a field that must be there. `None` always comes with a fault.
    pub fn required<T: Kind>(&mut self, field: &str) -> Option<T> {
        if !self.table.contains_key(field) {
            self.fault(field, Problem::Missing);
        }
        self.optional(field)
    }

    pub fn fault(&mut self, field: &str, problem: Problem) {
        self.faults.push(self.at.field(field).is(problem));
    }

    /// Every fault of this table.
    pub fn end(mut self) -> Vec<Fault> {
        for field in std::mem::take(&mut self.table).keys() {
            self.fault(field, Problem::Unknown);
        }
        self.faults
    }
}
