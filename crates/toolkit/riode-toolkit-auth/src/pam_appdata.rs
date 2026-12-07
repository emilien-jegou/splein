// Responsibility: The opaque `appdata` libpam hands back to the conversation callback, released by scope.

/// The `appdata` libpam points at, released when this goes out of scope.
///
/// The pointer has to be raw for the C contract, and every `return` in
/// `run_pam` used to lose it: the failure path that never reached `pam_end`
/// leaked the box, and so did the success path, which reached it. A guard makes
/// the release unconditional — it drops after `pam_end` in the one path that
/// gets there, and on the early returns that do not.
pub(crate) struct AppData<T>(*mut T);

impl<T> AppData<T> {
    pub(crate) fn new(payload: T) -> Self {
        Self(Box::into_raw(Box::new(payload)))
    }

    pub(crate) fn as_ptr(&self) -> *mut T {
        self.0
    }
}

impl<T> Drop for AppData<T> {
    fn drop(&mut self) {
        if self.0.is_null() {
            return;
        }
        // SAFETY: the pointer is the one `new` made, and a drop runs once — after
        // libpam can no longer call the conversation, since that call is inside
        // the scope that owns this guard.
        unsafe { drop(Box::from_raw(self.0)) };
    }
}

#[cfg(test)]
mod appdata_tests {
    use super::AppData;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    /// Counts its own drop, so the guard's release is observable.
    struct Witness(Arc<AtomicUsize>);

    impl Drop for Witness {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn the_box_is_released_when_the_guard_goes() {
        let drops = Arc::new(AtomicUsize::new(0));
        let guard = AppData::new(Witness(Arc::clone(&drops)));
        assert!(!guard.as_ptr().is_null());
        assert_eq!(drops.load(Ordering::SeqCst), 0, "alive while the guard is");
        drop(guard);
        assert_eq!(drops.load(Ordering::SeqCst), 1, "released exactly once");
    }

    /// The shape of the leak: a path that returns before `pam_end`.
    #[test]
    fn an_early_return_still_releases_the_box() {
        fn start(drops: Arc<AtomicUsize>) -> Result<(), &'static str> {
            let _guard = AppData::new(Witness(drops));
            Err("pam_start failed")
        }

        let drops = Arc::new(AtomicUsize::new(0));
        assert!(start(Arc::clone(&drops)).is_err());
        assert_eq!(
            drops.load(Ordering::SeqCst),
            1,
            "a failed start must not leak the conversation"
        );
    }
}
