// libs/auth.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

use riode_toolkit_auth::{auth_greetd, GreetdStep};

fn Pgauth_F0_login(user: &str, password: String) -> bool {
    let mut answered = false;

    match auth_greetd(user, &["Hyprland".to_string()], |secret| {
        if secret && !answered {
            answered = true;
            Some(password.clone())
        } else {
            None // a second prompt, or a visible one, cancels rather than guesses
        }
    }) {
        GreetdStep::Authenticated => true,
        GreetdStep::Message { message, error, .. } => {
            tracing::warn!("greetd: {message} (error: {error})");
            false
        }
        GreetdStep::Failed(message) => {
            tracing::warn!("greetd: {message}");
            false
        }
    }
}
