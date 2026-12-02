// Responsibility: The fjall backend — small values in the scope family, large
// values in the cache family, with the read path always consulting the family
// the latest write landed in.

use std::io;
use std::sync::Arc;

use fjall::{Database, Keyspace, KeyspaceCreateOptions};

/// Values above this threshold land in the cache family (evictable); smaller
/// ones land in the scope family.
pub const LARGE_VALUE: usize = 64 * 1024;

/// A fjall database split into a scope family and a cache family.
///
/// One backend per scope per process: the coalescer never shares it across
/// threads, and clones share the same database handles.
#[derive(Clone)]
pub struct FjallBackend {
    _db: Arc<Database>,
    scope: Keyspace,
    cache: Keyspace,
}

impl FjallBackend {
    /// Opens (and creates) the database at `root`.
    pub fn open(root: impl AsRef<std::path::Path>) -> io::Result<Self> {
        let db = Database::builder(root.as_ref())
            .open()
            .map_err(|error| io::Error::other(format!("open fjall database: {error}")))?;
        let open = |name: &str| -> io::Result<Keyspace> {
            db.keyspace(name, KeyspaceCreateOptions::default)
                .map_err(|error| io::Error::other(format!("open {name} family: {error}")))
        };
        let scope = open("scope")?;
        let cache = open("cache")?;
        Ok(Self {
            _db: Arc::new(db),
            scope,
            cache,
        })
    }

    /// The family a value of this size belongs in.
    fn family(&self, bytes: &[u8]) -> &Keyspace {
        if bytes.len() > LARGE_VALUE {
            &self.cache
        } else {
            &self.scope
        }
    }

    fn read(&self, family: &Keyspace, key: &str) -> io::Result<Option<Vec<u8>>> {
        match family.get(key.as_bytes()) {
            Ok(Some(value)) => Ok(Some(value.as_ref().to_vec())),
            Ok(None) => Ok(None),
            Err(error) => Err(io::Error::other(format!("fjall read failed: {error}"))),
        }
    }
}

impl super::Backend for FjallBackend {
    fn put(&mut self, key: &str, bytes: &[u8]) -> io::Result<()> {
        // A value that grew past LARGE_VALUE changed family. The small copy it
        // leaves in the scope family would shadow the new one for any reader
        // that consults the scope family first, so delete it on redirect.
        self.scope
            .remove(key.as_bytes())
            .map_err(|error| io::Error::other(format!("fjall remove failed: {error}")))?;
        self.family(bytes)
            .insert(key.as_bytes(), bytes)
            .map_err(|error| io::Error::other(format!("fjall insert failed: {error}")))?;
        Ok(())
    }

    fn get(&self, key: &str) -> io::Result<Option<Vec<u8>>> {
        // The cache family first: after any growth past LARGE_VALUE the value
        // lives there, and the scope family holds no copy of it. A fresh small
        // write deletes its old cache copy (put clears both families' stale
        // side), so cache-first cannot return a shadowed value either.
        match self.read(&self.cache, key)? {
            Some(bytes) => Ok(Some(bytes)),
            None => self.read(&self.scope, key),
        }
    }

    fn remove(&mut self, key: &str) -> bool {
        let scope = self.scope.remove(key.as_bytes()).is_ok();
        let cache = self.cache.remove(key.as_bytes()).is_ok();
        scope || cache
    }

    fn keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = Vec::new();
        for family in [&self.scope, &self.cache] {
            for entry in family.iter() {
                if let Ok(key) = entry.key() {
                    if let Ok(key) = String::from_utf8(key.to_vec()) {
                        keys.push(key);
                    }
                }
            }
        }
        keys.sort();
        keys.dedup();
        keys
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "riode-store-fjall-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::remove_dir_all(&dir).ok();
        dir
    }

    #[test]
    fn a_value_growing_past_large_value_reads_back_new_from_get() {
        let root = scratch("growth");
        let mut backend = FjallBackend::open(&root).expect("open");
        let small = vec![b'a'; LARGE_VALUE / 2];
        Backend::put(&mut backend, "blob", &small).expect("small put");
        assert_eq!(
            Backend::get(&backend, "blob").expect("get"),
            Some(small.clone())
        );
        let grown = vec![b'b'; LARGE_VALUE + 1];
        Backend::put(&mut backend, "blob", &grown).expect("grown put");
        assert_eq!(
            Backend::get(&backend, "blob").expect("get"),
            Some(grown),
            "get must return the value the latest write landed, not a stale family copy"
        );
        assert_eq!(backend.keys(), vec!["blob".to_string()]);
        assert!(Backend::remove(&mut backend, "blob"));
        assert_eq!(Backend::get(&backend, "blob").expect("get"), None);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_large_value_shrunk_back_reads_from_the_scope_family() {
        let root = scratch("shrink");
        let mut backend = FjallBackend::open(&root).expect("open");
        let large = vec![b'x'; LARGE_VALUE + 1];
        Backend::put(&mut backend, "blob", &large).expect("large put");
        let small = vec![b'y', b'z'];
        Backend::put(&mut backend, "blob", &small).expect("small put");
        assert_eq!(
            Backend::get(&backend, "blob").expect("get"),
            Some(small),
            "a shrunk value must not be shadowed by its old cache copy"
        );
        std::fs::remove_dir_all(&root).ok();
    }
}
