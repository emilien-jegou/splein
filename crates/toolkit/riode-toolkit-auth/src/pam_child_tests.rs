// Responsibility: The validated service strings a PAM start hands to libpam.

use super::*;

#[test]
fn a_service_with_no_nul_becomes_three_c_strings() {
    let service = Service {
        config_dir: "/etc/pam.d",
        config: "polkit-1",
        user: "emilien",
    };

    let checked = CService::new(&service).expect("no field holds a NUL");

    assert_eq!(checked.config.to_str().expect("utf8"), "polkit-1");
    assert_eq!(checked.user.to_str().expect("utf8"), "emilien");
    assert_eq!(checked.config_dir.to_str().expect("utf8"), "/etc/pam.d");
}

#[test]
fn a_nul_in_any_field_names_that_field() {
    // The defect this replaces answered a NUL with the *empty* string, so libpam
    // was started with an empty service name and failed for a reason nothing
    // could read back. Each field is refused by name instead.
    for (field, service) in [
        (
            "user",
            Service {
                config_dir: "/etc/pam.d",
                config: "polkit-1",
                user: "emili\0en",
            },
        ),
        (
            "config",
            Service {
                config_dir: "/etc/pam.d",
                config: "polkit\0-1",
                user: "emilien",
            },
        ),
        (
            "config_dir",
            Service {
                config_dir: "/etc\0/pam.d",
                config: "polkit-1",
                user: "emilien",
            },
        ),
    ] {
        assert_eq!(
            CService::new(&service).err(),
            Some(ServiceError::InteriorNul { field }),
            "{field}"
        );
    }
}
