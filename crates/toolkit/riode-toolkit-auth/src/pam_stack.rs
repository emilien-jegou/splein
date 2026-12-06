// Responsibility: The installed PAM stacks a conversation may name — a closed set, so neither the
// service nor the directory is a caller's string.

/// The directory every conversation resolves its stack in.
///
/// One constant, not a parameter: the helper runs with libpam linked in, so the
/// directory decides which code PAM executes. A stack name from this directory is
/// auditable (`dpkg -S /etc/pam.d/<service>`); a path from a caller is not.
const PAM_DIR: &str = "/etc/pam.d";

/// The installed PAM stacks a conversation may name.
///
/// A closed set rather than a string. The helper executes whatever stack is
/// named, so a name a caller composed is code a caller chose; a variant is one
/// entry of [`PAM_DIR`] that an operator can audit. Adding a stack is a line
/// here and a file in `/etc/pam.d`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PamStack {
    /// polkit's own stack — what an authentication agent authenticates on.
    Polkit,
}

impl PamStack {
    /// Every stack this crate ships a name for.
    pub const ALL: [Self; 1] = [Self::Polkit];

    /// The `/etc/pam.d` entry this stack is.
    pub fn service(self) -> &'static str {
        match self {
            Self::Polkit => "polkit-1",
        }
    }

    /// The directory the stack resolves in.
    ///
    /// Crate-internal: the point of the enum is that a caller never names a
    /// directory, and a public accessor would be one more way to build a path
    /// from it.
    pub(crate) fn dir(self) -> &'static str {
        PAM_DIR
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stack is one component of the installed directory, never a path: the
    /// helper executes whatever it is handed, so a name that could climb out of
    /// `/etc/pam.d` would be a caller's code running as the helper.
    #[test]
    fn a_conversation_names_an_installed_stack() {
        for stack in PamStack::ALL {
            let service = stack.service();
            assert!(!service.is_empty(), "{stack:?} names a file");
            assert!(
                !service.contains('/') && !service.contains(".."),
                "{stack:?} is one component of {}, not a path: {service}",
                stack.dir()
            );
            assert_eq!(
                stack.dir(),
                PAM_DIR,
                "{stack:?} resolves in the installed directory"
            );
        }
        assert_eq!(PamStack::Polkit.service(), "polkit-1");
    }
}
