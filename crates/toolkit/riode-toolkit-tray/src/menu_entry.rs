// Responsibility: One menu entry and the two walks a renderer needs over the tree.

/// One menu entry, recursively. The wire's properties we care about are the
/// ones every real tray menu actually sets (quickshell's set, minus their
/// image plumbing): label/enabled/visible/icon/toggle/separator/submenu.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuEntry {
    pub id: i32,
    pub label: String,
    pub enabled: bool,
    pub visible: bool,
    pub is_separator: bool,
    pub icon_name: String,
    /// `Some(state)` for checkmark/radio entries: true checked, false
    /// unchecked, `None` indeterminate (the wire's -1).
    pub toggle: Option<Option<bool>>,
    pub submenu: Vec<MenuEntry>,
}

impl MenuEntry {
    /// Depth-first search by id (ids are unique per menu).
    ///
    /// An explicit stack and not a recursive call: the wire parse bounds how deep
    /// a menu can be, but a walker that recursed would put the render thread's
    /// stack on the tree's shape, and a tree built by hand has no parse behind it.
    pub fn find(&self, id: i32) -> Option<&MenuEntry> {
        let mut stack = vec![self];
        while let Some(entry) = stack.pop() {
            if entry.id == id {
                return Some(entry);
            }
            stack.extend(entry.submenu.iter());
        }
        None
    }

    /// Flattened visible entries, for simple row renderers: pre-order, so a
    /// parent precedes its children, which is the order a menu renders in.
    pub fn visible_items(&self) -> Vec<&MenuEntry> {
        let mut items = Vec::new();
        let mut stack: Vec<&MenuEntry> = self.submenu.iter().rev().collect();
        while let Some(entry) = stack.pop() {
            if !entry.visible {
                continue;
            }
            items.push(entry);
            stack.extend(entry.submenu.iter().rev());
        }
        items
    }
}
