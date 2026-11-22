use alloc::{collections::BTreeMap, vec, vec::Vec};
use core::{cell::UnsafeCell, ffi::CStr};
use forge::os::sync::{Mutex, OnceLock, ScopedLock};
use log::info;

use super::{Key, PART_COUNT, category, refresh};
use crate::{STOCK, catalog, storage};

const PATHS: [&CStr; 2] = [
    c"savedata:/palico_transmog.a",
    c"savedata:/palico_transmog.b",
];
const HEADER: usize = 8;
const CHECKSUM: usize = 4;
const ENTRY: usize = 8 + PART_COUNT * 2;
const MAX_ENTRIES: usize = 4096;
type Choices = BTreeMap<Key, [u16; PART_COUNT]>;

struct Profiles {
    mutex: Mutex,
    data: UnsafeCell<Option<(u32, Choices)>>,
}

// Only the entry point and menu callbacks load or save. The model hook shares
// their completed choices under the mutex, without holding it during file I/O.
unsafe impl Sync for Profiles {}
unsafe impl Send for Profiles {}

static PROFILES: OnceLock<Profiles> = OnceLock::new();

fn with_profiles<T>(f: impl FnOnce(&mut Option<(u32, Choices)>) -> T) -> T {
    let profiles = PROFILES.get_or_init(|| Profiles {
        mutex: Mutex::new(),
        data: UnsafeCell::new(None),
    });
    let _lock = ScopedLock::new(&profiles.mutex);
    f(unsafe { &mut *profiles.data.get() })
}

fn read(path: &CStr, buffer: &mut [u8]) -> Option<(u32, Choices)> {
    let size = storage::read_record(path, buffer)?;
    if size < HEADER + CHECKSUM || !(size - HEADER - CHECKSUM).is_multiple_of(ENTRY) {
        return None;
    }
    let (body, check) = buffer[..size].split_at(size - CHECKSUM);
    if &body[..4] != b"TMP1"
        || storage::checksum(body) != u32::from_le_bytes(check.try_into().ok()?)
    {
        return None;
    }
    let revision = u32::from_le_bytes(body[4..HEADER].try_into().ok()?);
    let mut choices = Choices::new();
    for entry in body[HEADER..].chunks_exact(ENTRY) {
        let key = Key::from_le_bytes(entry[..8].try_into().ok()?);
        let mut models = [STOCK; PART_COUNT];
        for (slot, raw) in entry[8..].chunks_exact(2).enumerate() {
            let model = u16::from_le_bytes([raw[0], raw[1]]);
            if catalog::supports_model(category(slot), model, None) {
                models[slot] = model;
            }
        }
        if key != 0 && models != [STOCK; PART_COUNT] {
            choices.insert(key, models);
        }
    }
    Some((revision, choices))
}

pub(crate) fn load() -> bool {
    if with_profiles(|profile| profile.is_some()) {
        return true;
    }
    let Some(_mount) = storage::Mount::open() else {
        return false;
    };
    let mut buffer = vec![0; HEADER + MAX_ENTRIES * ENTRY + CHECKSUM];
    let latest = PATHS
        .into_iter()
        .filter_map(|path| read(path, &mut buffer))
        .max_by_key(|(revision, _)| *revision)
        .unwrap_or_default();
    info!(
        "[free_transmog] loaded Palico profile {} ({} cats)",
        latest.0,
        latest.1.len()
    );
    with_profiles(|profile| *profile = Some(latest));
    true
}

pub(crate) fn selected(key: Key, slot: usize) -> u16 {
    with_profiles(|profile| {
        profile
            .as_ref()
            .and_then(|(_, choices)| choices.get(&key))
            .map_or(STOCK, |models| models[slot])
    })
}

pub(crate) fn choose(key: Key, slot: usize, model: u16) -> bool {
    if !load() {
        return false;
    }
    if selected(key, slot) == model {
        return true;
    }
    let Some((revision, mut choices)) = with_profiles(|profile| profile.clone()) else {
        return false;
    };
    let new_revision = revision + 1;
    let models = choices.entry(key).or_insert([STOCK; PART_COUNT]);
    models[slot] = model;
    if *models == [STOCK; PART_COUNT] {
        choices.remove(&key);
    }
    if choices.len() > MAX_ENTRIES {
        return false;
    }
    let Some(_mount) = storage::Mount::open() else {
        return false;
    };
    let mut data = Vec::with_capacity(HEADER + ENTRY * choices.len() + CHECKSUM);
    data.extend_from_slice(b"TMP1");
    data.extend_from_slice(&new_revision.to_le_bytes());
    for (key, models) in &choices {
        data.extend_from_slice(&key.to_le_bytes());
        for model in models {
            data.extend_from_slice(&model.to_le_bytes());
        }
    }
    data.extend_from_slice(&storage::checksum(&data).to_le_bytes());
    let path = PATHS[(new_revision & 1) as usize];
    let mut check = vec![0; data.len()];
    if !storage::write_record(path, &data)
        || storage::read_record(path, &mut check) != Some(data.len())
        || data != check
    {
        return false;
    }
    with_profiles(|profile| *profile = Some((new_revision, choices)));
    refresh(key, slot);
    info!("[free_transmog] saved Palico slot {} model {}", slot, model);
    true
}
