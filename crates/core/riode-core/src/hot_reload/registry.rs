// Responsibility: The reload loop's book of mounted components, by identity and by source file.

use super::imports::{FxHashMap, FxHashSet, Path, PathBuf};

#[derive(Default)]
pub struct ComponentRegistry {
    mounted: Vec<Box<str>>,
    mounted_set: FxHashSet<Box<str>>,
    file_to_instances: FxHashMap<PathBuf, FxHashSet<Box<str>>>,
}

impl ComponentRegistry {
    pub fn note_built(&mut self, instance: Box<str>, source_file: &'static str) {
        if self.mounted_set.insert(instance.clone()) {
            self.mounted.push(instance.clone());
        }
        self.file_to_instances
            .entry(PathBuf::from(source_file))
            .or_default()
            .insert(instance);
    }

    pub fn contains(&self, instance: &str) -> bool {
        self.mounted_set.contains(instance)
    }

    pub fn mounted(&self) -> &[Box<str>] {
        &self.mounted
    }

    pub fn instances_for_file(&self, path: &Path) -> Vec<Box<str>> {
        self.file_to_instances
            .get(path)
            .map(|set| {
                let mut out: Vec<Box<str>> = set.iter().cloned().collect();
                out.sort();
                out
            })
            .unwrap_or_default()
    }

    pub fn file_entries(&self) -> Vec<(PathBuf, Vec<Box<str>>)> {
        let mut out: Vec<_> = self
            .file_to_instances
            .iter()
            .map(|(f, set)| {
                let mut instances: Vec<_> = set.iter().cloned().collect();
                instances.sort();
                (f.clone(), instances)
            })
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    pub fn len(&self) -> usize {
        self.mounted.len()
    }

    pub fn is_empty(&self) -> bool {
        self.mounted.is_empty()
    }
}
