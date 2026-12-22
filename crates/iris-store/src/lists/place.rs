//! Saved places, which items can point at.

use crate::refusal::{Refusal, Result};
use crate::rows::columns;
use crate::text::{clean_name, fold_name, natural_key};
use crate::workspace::{Edit, Reader, Row, Table};
use serde_json::Value;

const NAME_MAX: usize = 200;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Details {
    pub name: String,
    /// May have several lines, and be empty.
    pub address: String,
    /// Latitude and longitude, when somebody gave them. Nothing here looks them up.
    pub coordinates: Option<(f64, f64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub id: String,
    pub details: Details,
}

impl Details {
    fn columns(&self) -> Result<Row> {
        let name = clean_name(&self.name, NAME_MAX).map_err(|fault| Refusal::name("name", fault))?;
        // JSON has no number for these and would leave the place without coordinates
        if self.coordinates.is_some_and(|(lat, lon)| !lat.is_finite() || !lon.is_finite()) {
            return Err(Refusal::invalid("coordinates").into());
        }
        Ok(columns([
            ("name", name.into()),
            ("address", self.address.trim().into()),
            ("lat", self.coordinates.map(|(lat, _)| lat).into()),
            ("lon", self.coordinates.map(|(_, lon)| lon).into()),
        ]))
    }
}

/// Every place, by name.
pub fn all(r: &Reader) -> Result<Vec<Place>> {
    let mut places = r.rows("SELECT id, name, address, lat, lon FROM place ORDER BY created_at, id", [], |r| {
        let coordinates = r.get::<_, Option<f64>>(3)?.zip(r.get(4)?);
        Ok(Place { id: r.get(0)?, details: Details { name: r.get(1)?, address: r.get(2)?, coordinates } })
    })?;
    places.sort_by_cached_key(|place| natural_key(&place.details.name));
    Ok(places)
}

/// The places called `name`, upper and lower case aside. Names of places need not be unique: there may be two "Zahnarzt".
pub fn find(r: &Reader, name: &str) -> Result<Vec<Place>> {
    let name = fold_name(name.trim());
    Ok(all(r)?.into_iter().filter(|place| fold_name(&place.details.name) == name).collect())
}

/// Adds a place and returns its id.
pub fn create(e: &mut Edit, details: &Details) -> Result<String> {
    Ok(e.insert(Table::Place, details.columns()?)?)
}

/// Changes a place to what `change` makes of it.
pub fn update(e: &mut Edit, id: &str, change: impl FnOnce(&mut Details)) -> Result<()> {
    let place = all(e)?.into_iter().find(|place| place.id == id);
    let mut details = place.ok_or_else(|| Refusal::not_found("id", id))?.details;
    change(&mut details);
    Ok(e.update(Table::Place, id, details.columns()?)?)
}

/// Deletes a place. The items that point at it stay and lose it. Returns how many there were.
pub fn delete(e: &mut Edit, id: &str) -> Result<usize> {
    e.need(Table::Place, id)?;
    let items: Vec<String> = e.rows("SELECT id FROM task WHERE place_id = ?1", [id], |r| r.get(0))?;
    for item in &items {
        e.update(Table::Task, item, columns([("place_id", Value::Null)]))?;
    }
    e.delete(Table::Place, id)?;
    Ok(items.len())
}
