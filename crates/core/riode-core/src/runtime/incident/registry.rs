// Responsibility: The built-in incident registry — bounded, deduped, counted, and the
// default sink every capture falls back to.

use super::sink::Sink;
use super::value::Incident;
use parking_lot::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

/// Cap on distinct incidents: a loop that fails with a fresh message every
/// iteration is a runaway, not a bug report.
pub(super) const INCIDENT_LIMIT: usize = 64;

/// The engine's own record of what it swallowed.
///
/// One entry per distinct failure; repeats increment `count` instead of growing
/// the list. Bounded on purpose: the registry is a diagnostic aid, not a log
/// file, and a runaway must not become the leak that kills the app.
#[derive(Default)]
pub struct Registry {
    incidents: Mutex<Vec<Incident>>,
    suppressed: AtomicUsize,
}

impl Registry {
    /// An empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Every distinct incident held, oldest first.
    pub fn incidents(&self) -> Vec<Incident> {
        self.incidents.lock().clone()
    }

    /// Every incident recorded under `run`, oldest first.
    pub fn incidents_for(&self, run: u64) -> Vec<Incident> {
        self.incidents
            .lock()
            .iter()
            .filter(|incident| incident.run == run)
            .cloned()
            .collect()
    }

    /// Forgets everything. For a dev overlay's "clear" and for tests.
    pub fn clear(&self) {
        self.incidents.lock().clear();
        self.suppressed.store(0, Ordering::Relaxed);
    }

    /// How many incidents were dropped past [`INCIDENT_LIMIT`].
    pub fn suppressed(&self) -> usize {
        self.suppressed.load(Ordering::Relaxed)
    }

    /// How many distinct incidents are held.
    pub fn len(&self) -> usize {
        self.incidents.lock().len()
    }

    /// Whether nothing has been recorded.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Sink for Registry {
    fn record(&self, incident: Incident) -> Incident {
        let key = incident.key();
        let mut incidents = self.incidents.lock();
        if let Some(existing) = incidents.iter_mut().find(|held| held.key() == key) {
            existing.count += 1;
            return existing.clone();
        }
        if incidents.len() >= INCIDENT_LIMIT {
            self.suppressed.fetch_add(1, Ordering::Relaxed);
            return incident;
        }
        incidents.push(incident.clone());
        incident
    }

    fn incidents(&self) -> Vec<Incident> {
        Registry::incidents(self)
    }
}

/// The sink every capture falls back to when the application installs none.
pub fn default_registry() -> Arc<Registry> {
    static DEFAULT: OnceLock<Arc<Registry>> = OnceLock::new();
    Arc::clone(DEFAULT.get_or_init(|| Arc::new(Registry::new())))
}


