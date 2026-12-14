// 47SystemToolkits.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

#[component]
pub fn Pg47_F0_Page() -> impl IntoElement {
    use riode_toolkit_common::use_runtime;
    use riode_toolkit_dbus::{BusKind, DBusObject, PropertyGroup};

    let battery = PropertyGroup::subscribe(
        use_runtime(), BusKind::System,
        DBusObject::new("org.bluez", "/org/bluez/hci0/dev_XX")
            .interface("org.bluez.Battery1"),
    );

    view! {
        // the head updates on PropertiesChanged; the view re-reads
        <text fs=13>{battery.get::<u32>("Percentage").map(|v| v.to_string()).unwrap_or_default()}</text>
    }
}
