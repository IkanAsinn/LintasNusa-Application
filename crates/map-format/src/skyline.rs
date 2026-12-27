use crate::ObjectPlacement;
use geo::Island;

/// All towers of a region in one list. They are drawn from kilometres away,
/// where no chunk is loaded. The chunks have the same objects, for whatever
/// happens next to them.
#[derive(Clone, Debug, PartialEq)]
pub struct Skyline {
    pub island: Island,
    pub synthetic: bool,
    /// Index of the chunk that each belongs to, and the object as it is there.
    pub towers: Vec<([i32; 2], ObjectPlacement)>,
}
