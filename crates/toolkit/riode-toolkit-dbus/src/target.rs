// Responsibility: Named DBus object and interface targets for toolkit subscriptions.

/// One service object, identified by its destination and object path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DBusObject<'a> {
    pub(crate) destination: &'a str,
    pub(crate) path: &'a str,
}

impl<'a> DBusObject<'a> {
    /// Names the service object watched by a toolkit subscription.
    pub fn new(destination: &'a str, path: &'a str) -> Self {
        Self { destination, path }
    }

    /// Selects one interface on this object for a property subscription.
    pub fn interface(self, interface: &'a str) -> DBusInterface<'a> {
        DBusInterface {
            object: self,
            interface,
        }
    }
}

/// One interface on a DBus service object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DBusInterface<'a> {
    pub(crate) object: DBusObject<'a>,
    pub(crate) interface: &'a str,
}
