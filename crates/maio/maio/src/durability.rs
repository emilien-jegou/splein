// Responsibility: What a journal acknowledgement covers — the store's durability mode and the token it hands back.

use maio_core::AssetId;

/// What an acknowledgement covers, decided once when the store is opened.
///
/// This exists because "saved" was a boolean with two meanings: a record in the
/// journal file's page cache is safe from a *process* crash and not from a
/// machine crash, and a caller that reports it as durable is wrong about the
/// second. The mode is a property of the store, so it is chosen at the door and
/// then read off every acknowledgement rather than passed again at each write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Durability {
    /// The record is in the journal file's page cache. A process crash loses
    /// nothing; a machine crash or power loss can lose the tail.
    Buffered,
    /// The record's bytes and the file's new length reached the medium
    /// (`fdatasync`). The manifest's *directory entry* is not covered: a
    /// manifest created by this very write can still vanish with the
    /// directory's metadata, and nothing here syncs a directory.
    Synced,
}

/// Handed back by every write the store accepted.
///
/// The point of the type is that a call site cannot say "durable" without
/// having read [`Acknowledged::durability`]: the promise travels with the
/// answer instead of living in a doc comment about a flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Acknowledged {
    durability: Durability,
    wrote: bool,
}

impl Acknowledged {
    pub(crate) fn new(durability: Durability, wrote: bool) -> Self {
        Self { durability, wrote }
    }

    /// What this acknowledgement covers — the honest answer to "is it saved".
    pub fn durability(self) -> Durability {
        self.durability
    }

    /// Whether a record was appended, as opposed to an unchanged one standing.
    ///
    /// A re-registration of untouched bytes appends nothing, so the earlier
    /// acknowledgement is the one that still holds.
    pub fn wrote(self) -> bool {
        self.wrote
    }
}

/// A registered task: its identity, and what the journal promised about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Registered {
    id: AssetId,
    ack: Acknowledged,
}

impl Registered {
    pub(crate) fn new(id: AssetId, ack: Acknowledged) -> Self {
        Self { id, ack }
    }

    /// The task's identity — the value a [`Maiodb::complete`](crate::Maiodb::complete) call takes.
    pub fn id(self) -> AssetId {
        self.id
    }

    /// What the journal promised when the task was recorded.
    pub fn ack(self) -> Acknowledged {
        self.ack
    }
}
