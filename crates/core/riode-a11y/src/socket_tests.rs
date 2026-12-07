// Responsibility: The registered D-Bus surface — the members we publish equal the members we document.

use super::socket::EXPOSED;

/// The member names the `#[zbus::interface]` impl in `socket.rs` actually
/// declares, spelled the way D-Bus spells them (`get_items` → `GetItems`).
///
/// Read from the source rather than from a live connection: introspection needs
/// a session bus, and the point of the check is that a *declaration* cannot
/// drift from a documented list — which is knowable statically.
fn declared_members() -> Vec<String> {
    let source = include_str!("socket.rs");
    let Some(attribute) = source.find("#[zbus::interface") else {
        return Vec::new();
    };
    let rest = &source[attribute..];
    let Some(end) = rest.find("\n}\n") else {
        return Vec::new();
    };
    rest[..end]
        .lines()
        .filter_map(|line| line.trim().strip_prefix("fn "))
        .filter_map(|name| name.split('(').next())
        .map(pascal_case)
        .collect()
}

/// `get_items` → `GetItems`: zbus turns a snake_case method into a PascalCase
/// D-Bus member.
fn pascal_case(snake: &str) -> String {
    snake
        .split('_')
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect::<String>(),
                None => String::new(),
            }
        })
        .collect()
}

#[test]
fn the_served_members_are_the_documented_ones() {
    let mut declared = declared_members();
    let mut exposed: Vec<String> = EXPOSED.iter().map(|name| name.to_string()).collect();
    assert!(!declared.is_empty(), "the interface impl was found");
    declared.sort();
    exposed.sort();
    assert_eq!(
        declared, exposed,
        "EXPOSED names what a client may rely on; the interface must serve exactly that"
    );
}

#[test]
fn the_published_list_is_not_empty() {
    // A bridge that publishes nothing at all should say so out loud rather than
    // reading like a list that happens to be empty.
    assert!(!EXPOSED.is_empty());
}
