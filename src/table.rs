use std::ptr::NonNull;

use crate::{
    object::{ObjString, allocate_obj},
    value::Value,
};

#[derive(Clone)]
enum Entry {
    Empty,
    Tombstone,
    Occupied {
        key: NonNull<ObjString>,
        value: Value,
    },
}

pub(crate) struct Table {
    count: usize,
    entries: Vec<Entry>,
}

const TABLE_MAX_LOAD: f64 = 0.75;

impl Table {
    pub(crate) fn new() -> Self {
        Self {
            count: 0,
            entries: Vec::new(),
        }
    }

    fn find_entry(entries: &[Entry], key: NonNull<ObjString>) -> usize {
        let mut index = (unsafe { key.as_ref().hash } as usize) % entries.len();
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
                    if *k == key {
                        return index;
                    }
                }
            }

            index = (index + 1) % entries.len();
        }
    }

    pub(crate) fn get(&self, key: NonNull<ObjString>) -> Option<Value> {
        if self.count == 0 {
            return None;
        }

        let index = Self::find_entry(&self.entries, key);
        match &self.entries[index] {
            Entry::Occupied { value, .. } => return Some(value.clone()),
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
                    let dest = Self::find_entry(&entries, key);
                    entries[dest] = Entry::Occupied { key, value };
                    self.count += 1;
                }
            });

        self.entries = entries;
    }

    pub(crate) fn set(&mut self, key: NonNull<ObjString>, value: Value) -> bool {
        if (self.count + 1) as f64 > (self.entries.len() as f64) * TABLE_MAX_LOAD {
            let capacity = if self.entries.len() < 8 {
                8
            } else {
                self.entries.len() * 2
            };
            self.adjust_capacity(capacity);
        }

        let index = Self::find_entry(&self.entries, key);
        let entry = &mut self.entries[index];
        let is_new_key = matches!(entry, Entry::Empty | Entry::Tombstone);
        if matches!(entry, Entry::Empty) {
            self.count = self.count + 1;
        }

        *entry = Entry::Occupied { key, value };
        is_new_key
    }

    pub(crate) fn delete(&mut self, key: NonNull<ObjString>) -> bool {
        if self.count == 0 {
            return false;
        }

        let index = Self::find_entry(&self.entries, key);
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
                self.set(key.clone(), value.clone());
            }
        });
    }
}

pub(crate) struct StringTable {
    table: Table,
}

impl StringTable {
    pub(crate) fn new() -> Self {
        Self {
            table: Table::new(),
        }
    }

    pub(crate) fn take(&mut self, chars: String) -> NonNull<ObjString> {
        let hash = ObjString::hash_string(&chars);

        match self.find(&chars, hash) {
            Some(s) => s,
            None => self.allocate_string(chars, hash),
        }
    }

    pub(crate) fn copy(&mut self, chars: &str) -> NonNull<ObjString> {
        let hash = ObjString::hash_string(chars);

        match self.find(chars, hash) {
            Some(s) => s,
            None => self.allocate_string(chars.to_owned(), hash),
        }
    }

    fn find(&self, chars: &str, hash: u32) -> Option<NonNull<ObjString>> {
        if self.table.count == 0 {
            return None;
        }

        let mut index = (hash as usize) % self.table.entries.len();
        loop {
            match &self.table.entries[index] {
                Entry::Empty => return None,
                Entry::Tombstone => {}
                Entry::Occupied { key, .. } => {
                    let s = unsafe { key.as_ref() };
                    if s.hash == hash && s.chars == chars {
                        return Some(*key);
                    }
                }
            }

            index = (index + 1) % self.table.entries.len();
        }
    }

    fn allocate_string(&mut self, chars: String, hash: u32) -> NonNull<ObjString> {
        let string = allocate_obj(ObjString::new(chars, hash));
        self.table.set(string, Value::Nil);
        string
    }
}
