use crate::{object::ObjIdx, value::Value};

#[derive(Clone)]
pub(crate) struct Key {
    pub(crate) idx: ObjIdx,
    pub(crate) hash: u32,
}

#[derive(Clone)]
pub(crate) enum Entry {
    Empty,
    Tombstone,
    Occupied { key: Key, value: Value },
}

pub(crate) struct Table {
    pub(crate) count: usize,
    pub(crate) entries: Vec<Entry>,
}

const TABLE_MAX_LOAD: f64 = 0.75;

impl Table {
    pub(crate) fn new() -> Self {
        Self {
            count: 0,
            entries: Vec::new(),
        }
    }

    fn find_entry(entries: &[Entry], key: ObjIdx, hash: u32) -> usize {
        let mut index = (hash as usize) % entries.len();
        let mut tombstone: Option<usize> = None;

        loop {
            match &entries[index] {
                Entry::Empty => return tombstone.unwrap_or(index),
                Entry::Tombstone => {
                    if tombstone.is_none() {
                        tombstone = Some(index);
                    }
                }
                Entry::Occupied { key: k, .. } => {
                    if k.idx == key {
                        return index;
                    }
                }
            }

            index = (index + 1) % entries.len();
        }
    }

    pub(crate) fn get(&self, key: ObjIdx, hash: u32) -> Option<Value> {
        if self.count == 0 {
            return None;
        }

        let index = Self::find_entry(&self.entries, key, hash);
        match &self.entries[index] {
            Entry::Occupied { value, .. } => return Some(*value),
            _ => return None,
        }
    }

    fn adjust_capacity(&mut self, capacity: usize) {
        let mut entries = vec![Entry::Empty; capacity];
        self.count = 0;

        std::mem::take(&mut self.entries)
            .into_iter()
            .for_each(|entry| {
                if let Entry::Occupied { key, value } = entry {
                    let dest = Self::find_entry(&entries, key.idx, key.hash);
                    entries[dest] = Entry::Occupied { key, value };
                    self.count += 1;
                }
            });

        self.entries = entries;
    }

    pub(crate) fn set(&mut self, key: ObjIdx, value: Value, hash: u32) -> bool {
        if (self.count + 1) as f64 > (self.entries.len() as f64) * TABLE_MAX_LOAD {
            let capacity = if self.entries.len() < 8 {
                8
            } else {
                self.entries.len() * 2
            };
            self.adjust_capacity(capacity);
        }

        let index = Self::find_entry(&self.entries, key, hash);
        let entry = &mut self.entries[index];
        let is_new_key = matches!(entry, Entry::Empty | Entry::Tombstone);
        if matches!(entry, Entry::Empty) {
            self.count = self.count + 1;
        }

        *entry = Entry::Occupied {
            key: Key { idx: key, hash },
            value,
        };
        is_new_key
    }

    pub(crate) fn delete(&mut self, key: ObjIdx, hash: u32) -> bool {
        if self.count == 0 {
            return false;
        }

        let index = Self::find_entry(&self.entries, key, hash);
        match &self.entries[index] {
            Entry::Occupied { .. } => {
                self.entries[index] = Entry::Tombstone;
                true
            }
            _ => false,
        }
    }

    fn _add_all(&mut self, from: &Table) {
        from.entries.iter().for_each(|entry| {
            if let Entry::Occupied { key, value } = entry {
                self.set(key.idx, *value, key.hash);
            }
        });
    }
}
