//! Everything that makes up the part in the window.

use gridfinity::{BinUnits, Drawer, Item, Magnet, Screw};

use crate::app::Kind;
use crate::bed::Splits;
use crate::label::LabelChoices;
use crate::part::Colours;
use crate::settings::Settings;

/// The part as chosen, with the options of the other kinds of part, as those come back
/// when the kind changes. Two of these are equal if nothing was changed between them.
///
/// Settings, the view and which item is selected are not part of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub kind: Kind,
    pub units: BinUnits,
    pub colours: Colours,
    pub magnet_holes: bool,
    pub magnet: Magnet,
    pub fit_drawer: bool,
    pub drawer: Drawer,
    pub screw_holes: bool,
    pub screw: Screw,
    pub splits: Splits,
    pub stacking_lip: bool,
    pub scoop: bool,
    pub scoop_radius: f64,
    pub label_tab: bool,
    /// The font is kept by name.
    pub label: LabelChoices,
    pub shadow_lip: bool,
    pub clearance: f64,
    /// Copies share the outlines, which are the largest part.
    pub items: Vec<Item>,
}

impl Snapshot {
    /// The part that the app starts with, but with these items.
    pub fn new(settings: &Settings, items: Vec<Item>) -> Self {
        Self {
            kind: settings.kind,
            units: settings.units,
            colours: settings.colours,
            magnet_holes: settings.magnet_holes,
            magnet: settings.magnet,
            fit_drawer: settings.fit_drawer,
            drawer: settings.drawer,
            screw_holes: settings.screw_holes,
            screw: settings.screw,
            splits: settings.splits,
            stacking_lip: settings.stacking_lip,
            scoop: settings.scoop,
            scoop_radius: settings.scoop_radius,
            label_tab: settings.label_tab,
            label: settings.label.clone(),
            shadow_lip: settings.shadow_lip,
            clearance: settings.clearance,
            items,
        }
    }
}
