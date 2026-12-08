use super::image::Image;
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Volume(pub usize, pub usize);

impl std::fmt::Display for Volume {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.0 + 1, self.1 + 1)
    }
}

#[derive(Clone, Debug, Hash)]
pub enum Entry {
    Directory,
    File,
    Image(Arc<Image>, u32),
    Span { owner: String, mb: u32 },
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 48 && !name.starts_with('.') && !name.ends_with('.')
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || b" _.-".contains(&c))
}

pub fn child(directory: &str, name: &str) -> String {
    if directory.is_empty() {
        name.to_ascii_uppercase()
    } else {
        format!("{directory}\\{}", name.to_ascii_uppercase())
    }
}

#[derive(Clone, Debug, Hash)]
pub struct Partition {
    pub kind: &'static str,
    pub id: &'static str,
    pub fs: &'static str,
    pub label: &'static str,
    pub size: u32,
    pub base_used: u32,
    pub entries: BTreeMap<String, Entry>,
}

impl Partition {
    pub fn used(&self) -> u32 {
        self.base_used + self.entries.values().map(|entry| match entry {
            Entry::Image(_, mb) | Entry::Span { mb, .. } => *mb,
            _ => 0,
        }).sum::<u32>()
    }

    pub fn mkdir(&mut self, directory: &str, name: &str) -> Result<(), &'static str> {
        if !valid_name(name) {
            return Err("Invalid directory name.");
        }
        let path = child(directory, name);
        if self.entries.contains_key(&path) {
            return Err("A file or directory with that name already exists.");
        }
        self.entries.insert(path, Entry::Directory);
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct Drive {
    pub size: u32,
    pub cylinders: u32,
    pub description: &'static str,
    pub parts: Vec<Partition>,
}
