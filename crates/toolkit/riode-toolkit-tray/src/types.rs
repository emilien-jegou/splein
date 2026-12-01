// Responsibility: Wire enums and value types of the StatusNotifierItem protocol.

/// An item's attention state, from the wire `Status` strings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrayStatus {
    /// Idle — the shell may hide it.
    #[default]
    Passive,
    /// Conveys information the user probably wants to see.
    Active,
    /// Needs attention (low battery, update pending).
    NeedsAttention,
}

impl TrayStatus {
    /// Parses the wire representation into this value; unrecognized values fall back to the documented default.
    pub fn from_wire(wire: &str) -> Self {
        match wire {
            "Active" => Self::Active,
            "NeedsAttention" => Self::NeedsAttention,
            _ => Self::Passive,
        }
    }
}

/// What kind of thing the item is, from the wire `Category` strings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrayCategory {
    /// Hardware controls (battery, volume).
    Hardware,
    /// System services (IMEs, indexing).
    SystemServices,
    /// The fallback: general applications.
    #[default]
    ApplicationStatus,
    /// Communication apps (messengers, email).
    Communications,
}

impl TrayCategory {
    /// Parses the wire representation into this value; unrecognized values fall back to the documented default.
    pub fn from_wire(wire: &str) -> Self {
        match wire {
            "Hardware" => Self::Hardware,
            "SystemServices" => Self::SystemServices,
            "Communications" => Self::Communications,
            _ => Self::ApplicationStatus,
        }
    }
}

/// One ARGB32 icon bitmap from the `a(iiay)` wire arrays. Most items ship a
/// theme icon name instead; the pixmap is the fallback for iconless daemons.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrayPixmap {
    pub width: i32,
    pub height: i32,
    /// Packed ARGB32 rows, `rowstride` per row (network byte order per spec).
    pub data: Vec<u8>,
}

/// The text part of an item's tooltip (the icon part rides the pixmap lists).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrayToolTip {
    pub title: String,
    pub description: String,
}

// The wire's icon/tooltip payload parsing (used by the typed item views).

use zbus::zvariant::OwnedValue;

pub(crate) fn parse_tooltip(owned: &OwnedValue) -> Option<TrayToolTip> {
    let structure = owned.downcast_ref::<zbus::zvariant::Structure<'_>>().ok()?;
    let fields = structure.fields();
    Some(TrayToolTip {
        // ToolTip is (s iconName, (iiay) iconPixmap, s title, s description):
        // the icon name is field 0, the human title field 2.
        title: string_field(fields.get(2)?),
        description: string_field(fields.get(3)?),
    })
}

fn string_field(value: &zbus::zvariant::Value<'_>) -> String {
    value.try_clone().ok().and_then(|v| String::try_from(v).ok()).unwrap_or_default()
}

pub(crate) fn parse_pixmaps(owned: &OwnedValue) -> Option<Vec<TrayPixmap>> {
    let array = owned.downcast_ref::<zbus::zvariant::Array<'_>>().ok()?;
    let mut pixmaps = Vec::new();
    for entry in array.iter() {
        let structure = entry.downcast_ref::<zbus::zvariant::Structure<'_>>().ok()?;
        let fields = structure.fields();
        let (width, height, data) = match (fields.first(), fields.get(1), fields.get(2)) {
            (Some(w), Some(h), Some(d)) => (
                i32::try_from(w.try_clone().ok()?).ok()?,
                i32::try_from(h.try_clone().ok()?).ok()?,
                Vec::<u8>::try_from(d.try_clone().ok()?).ok()?,
            ),
            _ => continue,
        };
        pixmaps.push(TrayPixmap {
            width,
            height,
            data,
        });
    }
    Some(pixmaps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_reads_the_wire_strings() {
        assert_eq!(TrayStatus::from_wire("Passive"), TrayStatus::Passive);
        assert_eq!(TrayStatus::from_wire("Active"), TrayStatus::Active);
        assert_eq!(
            TrayStatus::from_wire("NeedsAttention"),
            TrayStatus::NeedsAttention
        );
        assert_eq!(TrayStatus::from_wire("junk"), TrayStatus::Passive);
    }

    #[test]
    fn category_reads_the_wire_strings() {
        assert_eq!(TrayCategory::from_wire("Hardware"), TrayCategory::Hardware);
        assert_eq!(
            TrayCategory::from_wire("SystemServices"),
            TrayCategory::SystemServices
        );
        assert_eq!(
            TrayCategory::from_wire("Communications"),
            TrayCategory::Communications
        );
        assert_eq!(
            TrayCategory::from_wire("ApplicationStatus"),
            TrayCategory::ApplicationStatus
        );
        assert_eq!(TrayCategory::from_wire("junk"), TrayCategory::ApplicationStatus);
    }
}
