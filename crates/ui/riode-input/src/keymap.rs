// Responsibility: The keymap — one table of chords to actions, with the scope, condition, repeat and capture policy a dispatcher resolves against.

use crate::chord::{parse_sequence, Chord};
use std::rc::Rc;

/// What a binding does when it wins.
pub type Action = Rc<dyn Fn()>;

/// An opaque scope identifier.
///
/// The keymap does not own the scope stack — the app does, and hands it to the dispatcher per
/// event. Keeping it an id rather than a handle means a scope that is popped cannot leave a stale
/// reference behind: an id that is no longer on the stack simply matches nothing.
pub type ScopeId = u32;

/// One entry in the table.
///
/// Everything a dispatcher needs to decide *whether* the binding applies and to run it, and nothing
/// else: no focus state, no engine node, no timing. Those belong to the dispatcher and the caller.
pub struct Binding {
    pub(crate) sequence: Vec<Chord>,
    pub(crate) action: &'static str,
    pub(crate) handler: Action,
    pub(crate) when: Option<Rc<dyn Fn() -> bool>>,
    pub(crate) allow_repeat: bool,
    pub(crate) capture: bool,
    pub(crate) scope: Option<ScopeId>,
}

impl Binding {
    /// Sets the condition under which this binding applies. Absent means always.
    pub fn when(&mut self, condition: impl Fn() -> bool + 'static) -> &mut Self {
        self.when = Some(Rc::new(condition));
        self
    }

    /// Whether an auto-repeat press fires this again.
    ///
    /// Default is `false`, because the bindings that hurt when repeated are the ones that mutate or
    /// open something. Movement keys opt in.
    pub fn allow_repeat(&mut self, on: bool) -> &mut Self {
        self.allow_repeat = on;
        self
    }

    /// Makes this a capture binding: resolved before the scopes, while the event is still on its
    /// way down. What a dialog uses to claim `Escape` regardless of who has focus.
    pub fn capture(&mut self) -> &mut Self {
        self.capture = true;
        self
    }

    /// Restricts the binding to one scope.
    pub fn in_scope(&mut self, scope: ScopeId) -> &mut Self {
        self.scope = Some(scope);
        self
    }

    /// Restricts the binding to the root scope, undoing [`Binding::in_scope`].
    pub fn at_root(&mut self) -> &mut Self {
        self.scope = None;
        self
    }

    pub fn action(&self) -> &'static str {
        self.action
    }

    pub fn chords(&self) -> &[Chord] {
        &self.sequence
    }

    pub fn scope_id(&self) -> Option<ScopeId> {
        self.scope
    }

    pub fn is_capture(&self) -> bool {
        self.capture
    }

    /// The binding's sequence in canonical spelling — the same string the table was built from.
    pub fn spelling(&self) -> String {
        self.sequence
            .iter()
            .map(Chord::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Whether this binding applies right now.
    pub(crate) fn applies(&self) -> bool {
        self.when.as_ref().is_none_or(|condition| condition())
    }

    /// Whether this press may fire the binding, honoring the repeat policy.
    pub(crate) fn accepts_repeat(&self, repeat: bool) -> bool {
        self.allow_repeat || !repeat
    }
}

/// A pair of bindings that can never both be reached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub chord: String,
    pub first: &'static str,
    pub second: &'static str,
    pub scope: Option<ScopeId>,
}

impl std::fmt::Display for Conflict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let scope = match self.scope {
            Some(id) => format!("scope {id}"),
            None => "the root scope".to_string(),
        };
        write!(
            f,
            "`{}` in {scope} is bound to both `{}` and `{}`; the later one can never win",
            self.chord, self.first, self.second
        )
    }
}

/// The table.
///
/// Data, not behaviour: building it is free of hooks and engine state, which is what lets a test
/// install a table, dispatch chords at it and assert which action won.
#[derive(Default)]
pub struct Keymap {
    bindings: Vec<Binding>,
}

impl Keymap {
    pub fn new() -> Self {
        Self::default()
    }

    /// Binds a sequence spelling — `"Primary+A"`, `"Ctrl+K Ctrl+C"` — to an action label.
    ///
    /// The label is a `&'static str` because it is an identity, not a caption: introspection,
    /// remapping and conflict reports all key off it. An unreadable chord **panics in debug
    /// builds** (naming the typo) and degrades to an inert binding in release, with a log: the
    /// same no-crash contract as the foundation literals, because keymaps can also be built from
    /// a user's own remapping file. An inert binding keeps an empty chord sequence, which no press
    /// can ever match, so the chained `when`/`in_scope`/`capture` calls still apply to it.
    #[track_caller]
    pub fn bind(
        &mut self,
        sequence: &str,
        action: &'static str,
        handler: impl Fn() + 'static,
    ) -> &mut Binding {
        let chords = match parse_sequence(sequence) {
            Ok(chords) => chords,
            Err(why) => {
                let msg = format!("keymap: cannot read `{sequence}` for `{action}`: {why}");
                #[cfg(debug_assertions)]
                panic!("{msg}");
                #[cfg(not(debug_assertions))]
                {
                    tracing::error!("{msg}; the binding is inert");
                    Vec::new()
                }
            }
        };
        self.bind_chords(chords, action, handler)
    }

    /// [`Keymap::bind`] for a sequence that was built rather than parsed.
    pub fn bind_chords(
        &mut self,
        sequence: Vec<Chord>,
        action: &'static str,
        handler: impl Fn() + 'static,
    ) -> &mut Binding {
        self.bindings.push(Binding {
            sequence,
            action,
            handler: Rc::new(handler),
            when: None,
            allow_repeat: false,
            capture: false,
            scope: None,
        });
        self.bindings.last_mut().expect("just pushed")
    }

    pub fn bindings(&self) -> &[Binding] {
        &self.bindings
    }

    pub fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }

    /// How many bindings the table holds — the index a fresh binding landed at, minus one.
    pub(crate) fn len(&self) -> usize {
        self.bindings.len()
    }

    /// The binding at `index`, for a controller applying one edit to the row it just created.
    pub(crate) fn binding_mut(&mut self, index: usize) -> Option<&mut Binding> {
        self.bindings.get_mut(index)
    }

    /// The spelling of the chord bound to an action, for a menu or a tooltip.
    pub fn chord_for(&self, action: &str) -> Option<String> {
        self.bindings
            .iter()
            .find(|binding| binding.action == action)
            .map(Binding::spelling)
    }

    /// The action a chord sequence runs, for a command palette reading the same table.
    pub fn label_for(&self, sequence: &[Chord]) -> Option<&'static str> {
        self.bindings
            .iter()
            .find(|binding| binding.sequence == sequence)
            .map(|binding| binding.action)
    }

    /// Re-points a bound action at a new chord — the remapping seam.
    ///
    /// Because the keymap is data, a config file can override a chord without touching code. The
    /// policy flags (`when`, `capture`, `allow_repeat`, scope) stay with the action, which is what
    /// a user expects when they change a shortcut: the behaviour should not change with it.
    pub fn rebind(&mut self, action: &str, sequence: &str) -> Result<(), String> {
        let chords = parse_sequence(sequence).map_err(|why| why.to_string())?;
        let binding = self
            .bindings
            .iter_mut()
            .find(|binding| binding.action == action)
            .ok_or_else(|| format!("keymap: no binding for `{action}`"))?;
        binding.sequence = chords;
        Ok(())
    }

    /// Removes every binding for an action. Returns whether anything was removed.
    pub fn unbind(&mut self, action: &str) -> bool {
        let before = self.bindings.len();
        self.bindings.retain(|binding| binding.action != action);
        self.bindings.len() != before
    }

    /// Removes one action's binding *in one scope*, leaving the same label elsewhere alone.
    ///
    /// What a closing scope needs: every dialog binds `Escape` under one label, and popping one must
    /// not disarm the other.
    pub fn unbind_in(&mut self, action: &str, scope: ScopeId) -> bool {
        let before = self.bindings.len();
        self.bindings
            .retain(|binding| !(binding.action == action && binding.scope == Some(scope)));
        self.bindings.len() != before
    }

    /// Bindings that can never both be reached: same sequence, same scope, same tier, and both
    /// unconditional.
    ///
    /// A condition that *might* overlap is deliberately not a conflict. `when` is an opaque
    /// closure, so two of them can only be compared by asking, and they are asked at dispatch time;
    /// reporting every conditional pair would make a scope with five mutually exclusive bindings
    /// look broken.
    pub fn conflicts(&self) -> Vec<Conflict> {
        let mut found = Vec::new();
        for (index, first) in self.bindings.iter().enumerate() {
            for second in &self.bindings[index + 1..] {
                let same_tier = first.capture == second.capture;
                let both_unconditional = first.when.is_none() && second.when.is_none();
                if same_tier && both_unconditional && first.sequence == second.sequence && first.scope == second.scope {
                    found.push(Conflict {
                        chord: first.spelling(),
                        first: first.action,
                        second: second.action,
                        scope: first.scope,
                    });
                }
            }
        }
        found
    }

    /// The candidate bindings for one press, in resolution order.
    ///
    /// Two axes, and they are not the same axis. Tier comes first — every capture binding outranks
    /// every ordinary one, because capture is what "before the event is delivered" means. Within a
    /// tier, capture walks the stack outermost-first (a window-level handler sees the key on its way
    /// down) while ordinary bindings walk it innermost-first (the closest handler wins on the way
    /// back up). The root scope is last in both, and a binding in a scope that is not on the stack is
    /// dropped: a popped scope must not keep answering keys.
    pub fn candidates(&self, scopes: &[ScopeId]) -> Vec<&Binding> {
        let mut ranked: Vec<(u8, usize, &Binding)> = Vec::with_capacity(self.bindings.len());
        for binding in &self.bindings {
            let tier = u8::from(!binding.capture);
            let rank = match binding.scope {
                None => scopes.len(),
                Some(id) => match scopes.iter().position(|scope| *scope == id) {
                    Some(index) if binding.capture => index,
                    Some(index) => scopes.len() - 1 - index,
                    None => continue,
                },
            };
            ranked.push((tier, rank, binding));
        }
        ranked.sort_by_key(|(tier, rank, _)| (*tier, *rank));
        ranked.into_iter().map(|(_, _, binding)| binding).collect()
    }
}

#[cfg(test)]
mod tests;
