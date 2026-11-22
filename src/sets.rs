use alloc::{vec, vec::Vec};
use core::ffi::CStr;
use log::info;

use crate::slots;
use crate::storage::{self, OLD_OUTFIT_SIZE, OUTFIT_SIZE, Outfit};

pub(crate) const COUNT: usize = 36;
const OLD_COUNT: usize = 10;
const NAME_SIZE: usize = 105;
const OLD_ENTRY_SIZE: usize = NAME_SIZE + OLD_OUTFIT_SIZE;
const ENTRY_SIZE: usize = NAME_SIZE + OUTFIT_SIZE;
const BODY_SIZE: usize = 8 + COUNT * ENTRY_SIZE;
const STEM: &str = "free_transmog_sets";
const LEGACY: [&CStr; 2] = [
    c"savedata:/free_transmog_sets.a",
    c"savedata:/free_transmog_sets.b",
];

#[derive(Clone, Copy, PartialEq, Eq)]
struct Set {
    name: [u8; NAME_SIZE],
    outfit: Outfit,
}

const EMPTY: Set = Set {
    name: [0; NAME_SIZE],
    outfit: Outfit::EMPTY,
};

#[derive(PartialEq, Eq)]
pub(crate) struct Library {
    profile: usize,
    revision: u32,
    entries: Vec<Set>,
}

impl Library {
    fn read(path: &CStr, profile: usize) -> Option<Self> {
        let mut bytes = vec![0; BODY_SIZE + 4];
        let size = storage::read_record(path, &mut bytes)?;
        let (count, entry_size) = match &bytes[..4] {
            b"TMS1" => (OLD_COUNT, OLD_ENTRY_SIZE),
            b"TMS2" => (COUNT, ENTRY_SIZE),
            _ => return None,
        };
        let body = 8 + count * entry_size;
        if size != body + 4
            || storage::checksum(&bytes[..body])
                != u32::from_le_bytes(bytes[body..size].try_into().ok()?)
        {
            return None;
        }
        let mut entries = vec![EMPTY; COUNT];
        for (entry, raw) in entries
            .iter_mut()
            .zip(bytes[8..body].chunks_exact(entry_size))
        {
            let name = CStr::from_bytes_until_nul(&raw[..NAME_SIZE]).ok()?;
            if name.is_empty() {
                continue;
            }
            name.to_str().ok()?;
            entry.name.copy_from_slice(&raw[..NAME_SIZE]);
            entry.outfit = Outfit::decode(&raw[NAME_SIZE..]);
        }
        Some(Self {
            profile,
            revision: u32::from_le_bytes(bytes[4..8].try_into().ok()?),
            entries,
        })
    }

    pub(crate) fn load() -> Option<Self> {
        let profile = slots::current()?;
        let _mount = storage::Mount::open()?;
        Some(
            (0..2)
                .filter_map(|copy| Self::read(&slots::path(STEM, profile, copy), profile))
                .max_by_key(|file| file.revision)
                .or_else(|| {
                    if slots::legacy(profile) {
                        LEGACY
                            .into_iter()
                            .filter_map(|path| Self::read(path, profile))
                            .max_by_key(|file| file.revision)
                    } else {
                        None
                    }
                })
                .unwrap_or(Self {
                    profile,
                    revision: 0,
                    entries: vec![EMPTY; COUNT],
                }),
        )
    }

    pub(crate) fn name(&self, slot: usize) -> Option<&CStr> {
        let name = CStr::from_bytes_until_nul(&self.entries[slot].name).ok()?;
        (!name.is_empty()).then_some(name)
    }

    pub(crate) fn save(&mut self, slot: usize, name: &str) -> bool {
        if name.is_empty()
            || name.len() >= NAME_SIZE
            || name.as_bytes().contains(&0)
            || slots::current() != Some(self.profile)
            || !storage::load_for(self.profile)
        {
            return false;
        }
        let Some(_mount) = storage::Mount::open() else {
            return false;
        };
        let mut next = Self {
            profile: self.profile,
            revision: self.revision + 1,
            entries: self.entries.clone(),
        };
        next.entries[slot] = EMPTY;
        next.entries[slot].name[..name.len()].copy_from_slice(name.as_bytes());
        next.entries[slot].outfit = storage::current_outfit(self.profile);

        let mut bytes = vec![0; BODY_SIZE + 4];
        bytes[..4].copy_from_slice(b"TMS2");
        bytes[4..8].copy_from_slice(&next.revision.to_le_bytes());
        for (entry, raw) in next
            .entries
            .iter()
            .zip(bytes[8..BODY_SIZE].chunks_exact_mut(ENTRY_SIZE))
        {
            raw[..NAME_SIZE].copy_from_slice(&entry.name);
            entry.outfit.encode(&mut raw[NAME_SIZE..]);
        }
        let check = storage::checksum(&bytes[..BODY_SIZE]);
        bytes[BODY_SIZE..].copy_from_slice(&check.to_le_bytes());
        let path = slots::path(STEM, self.profile, (next.revision & 1) as usize);
        if !storage::write_record(&path, &bytes)
            || Self::read(&path, self.profile).as_ref() != Some(&next)
        {
            return false;
        }
        *self = next;
        info!("[free_transmog] saved appearance set {}", slot + 1);
        true
    }

    pub(crate) fn apply(&self, slot: usize) -> bool {
        let applied = self.name(slot).is_some()
            && storage::apply_outfit(self.profile, self.entries[slot].outfit);
        if applied {
            info!("[free_transmog] applied appearance set {}", slot + 1);
        }
        applied
    }
}
