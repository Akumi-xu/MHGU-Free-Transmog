use core::ffi::CStr;
use core::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, Ordering::Relaxed};
use forge::fs::{file_exists, savedata};
use forge::mt::fs::{MtFile, OpenMode};
use forge::mt::object::Object;
use log::info;

use crate::{
    CATEGORY_COUNT, EMPTY_LOOK, INSECT_GLAIVE, KINSECT, STOCK, Visibility, WEAPON_COUNT, catalog,
    hunter, refresh_category, slots,
};

const STEM: &str = "free_transmog";
const LEGACY: [&CStr; 2] = [c"savedata:/free_transmog.a", c"savedata:/free_transmog.b"];
pub(crate) const OLD_OUTFIT_SIZE: usize = 2 * CATEGORY_COUNT;
pub(crate) const OUTFIT_SIZE: usize = OLD_OUTFIT_SIZE + 4;
const BODY_SIZE: usize = 8 + OUTFIT_SIZE;
const RECORD_SIZE: usize = BODY_SIZE + 4;
struct Profile {
    loaded: AtomicBool,
    revision: AtomicU32,
    choices: [AtomicU16; CATEGORY_COUNT],
    visibility: AtomicU32,
}

static PROFILES: [Profile; slots::COUNT] = [const {
    Profile {
        loaded: AtomicBool::new(false),
        revision: AtomicU32::new(0),
        choices: [const { AtomicU16::new(STOCK) }; CATEGORY_COUNT],
        visibility: AtomicU32::new(0),
    }
}; slots::COUNT];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Outfit {
    choices: [u16; CATEGORY_COUNT],
    visibility: u32,
}

impl Outfit {
    pub(crate) const EMPTY: Self = Self {
        choices: [STOCK; CATEGORY_COUNT],
        visibility: 0,
    };

    pub(crate) fn decode(bytes: &[u8]) -> Self {
        let legacy = bytes.len() == OLD_OUTFIT_SIZE;
        let mut outfit = Self::EMPTY;
        if !legacy {
            outfit.visibility = u32::from_le_bytes(bytes[OLD_OUTFIT_SIZE..].try_into().unwrap());
        }
        for (category, field) in bytes[..OLD_OUTFIT_SIZE].chunks_exact(2).enumerate() {
            let choice = u16::from_le_bytes([field[0], field[1]]);
            if legacy && category < WEAPON_COUNT {
                let mode = match choice {
                    EMPTY_LOOK => Visibility::AlwaysHidden,
                    0xfffe => Visibility::HiddenWhileSheathed,
                    _ => Visibility::Shown,
                };
                mode.set(&mut outfit.visibility, category);
            }
            if catalog::supports_selection(category, choice) {
                outfit.choices[category] = choice;
            }
        }
        outfit
    }

    pub(crate) fn encode(self, bytes: &mut [u8]) {
        for (field, choice) in bytes[..OLD_OUTFIT_SIZE]
            .chunks_exact_mut(2)
            .zip(self.choices)
        {
            field.copy_from_slice(&choice.to_le_bytes());
        }
        bytes[OLD_OUTFIT_SIZE..].copy_from_slice(&self.visibility.to_le_bytes());
    }

    fn apply(self, profile: &Profile, refresh: bool) {
        let weapon = if refresh {
            hunter(None).map(|hunter| usize::from(hunter.weapon))
        } else {
            None
        };
        for (category, (old, new)) in profile.choices.iter().zip(self.choices).enumerate() {
            if old.swap(new, Relaxed) != new
                && refresh
                && (category >= WEAPON_COUNT
                    || weapon == Some(category)
                    || (category == KINSECT && weapon == Some(usize::from(INSECT_GLAIVE))))
            {
                refresh_category(category);
            }
        }
        profile.visibility.store(self.visibility, Relaxed);
    }
}

pub(crate) struct Mount;

impl Mount {
    pub(crate) fn open() -> Option<Self> {
        savedata::mount().then(|| Self)
    }
}

impl Drop for Mount {
    fn drop(&mut self) {
        savedata::unmount();
    }
}

pub(crate) fn checksum(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811c_9dc5, |hash, &byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}

pub(crate) fn read_record(path: &CStr, data: &mut [u8]) -> Option<usize> {
    if !file_exists(path.to_str().ok()?) {
        return None;
    }
    let file = MtFile::open(path, OpenMode::Read).ok()?;
    let size = file.size();
    let complete = size <= data.len() && file.read(&mut data[..size]) == size;
    file.close();
    file.destroy();
    complete.then_some(size)
}

pub(crate) fn write_record(path: &CStr, data: &[u8]) -> bool {
    let Ok(file) = MtFile::open(path, OpenMode::Write) else {
        return false;
    };
    let written = file.write(data);
    file.close();
    file.destroy();
    written == data.len()
}

fn read(path: &CStr) -> Option<(u32, Outfit)> {
    let mut data = [0; RECORD_SIZE];
    let size = read_record(path, &mut data)?;
    let expected = match &data[..4] {
        b"TMG1" | b"TMG2" => RECORD_SIZE - 4,
        b"TMG3" => RECORD_SIZE,
        _ => return None,
    };
    let body = expected - 4;
    if size != expected
        || checksum(&data[..body]) != u32::from_le_bytes(data[body..size].try_into().ok()?)
    {
        return None;
    }
    let revision = u32::from_le_bytes(data[4..8].try_into().ok()?);
    Some((revision, Outfit::decode(&data[8..body])))
}

pub(crate) fn has_legacy_files() -> bool {
    [
        "savedata:/free_transmog.a",
        "savedata:/free_transmog.b",
        "savedata:/free_transmog_sets.a",
        "savedata:/free_transmog_sets.b",
        "savedata:/palico_transmog.a",
        "savedata:/palico_transmog.b",
    ]
    .into_iter()
    .any(file_exists)
}

pub(crate) fn load_for(slot: usize) -> bool {
    let profile = &PROFILES[slot];
    if profile.loaded.load(Relaxed) {
        return true;
    }
    let Some(_mount) = Mount::open() else {
        return false;
    };
    let latest = (0..2)
        .filter_map(|copy| read(&slots::path(STEM, slot, copy)))
        .max_by_key(|(revision, _)| *revision)
        .or_else(|| {
            slots::legacy(slot)
                .then(|| {
                    LEGACY
                        .into_iter()
                        .filter_map(read)
                        .max_by_key(|(revision, _)| *revision)
                })
                .flatten()
        });
    if let Some((revision, outfit)) = latest {
        profile.revision.store(revision, Relaxed);
        outfit.apply(profile, false);
        info!(
            "[free_transmog] loaded appearance profile {} for save slot {}",
            revision,
            slot + 1
        );
    }
    profile.loaded.store(true, Relaxed);
    true
}

pub(crate) fn load_current() -> bool {
    slots::current().is_some_and(load_for)
}

pub(crate) fn selected(slot: usize, category: usize) -> u16 {
    PROFILES[slot].choices[category].load(Relaxed)
}

pub(crate) fn visibility(slot: usize, weapon: usize) -> Visibility {
    Visibility::at(PROFILES[slot].visibility.load(Relaxed), weapon)
}

pub(crate) fn choose(category: usize, model: u16) -> bool {
    let Some(slot) = slots::current().filter(|&slot| load_for(slot)) else {
        return false;
    };
    let mut outfit = current_outfit(slot);
    if outfit.choices[category] == model {
        return true;
    }
    outfit.choices[category] = model;
    if !apply_outfit(slot, outfit) {
        return false;
    }
    info!(
        "[free_transmog] saved category {} selection {} in save slot {}",
        category,
        model,
        slot + 1
    );
    true
}

pub(crate) fn choose_visibility(weapon: usize, mode: Visibility) -> bool {
    let Some(slot) = slots::current().filter(|&slot| load_for(slot)) else {
        return false;
    };
    let mut outfit = current_outfit(slot);
    mode.set(&mut outfit.visibility, weapon);
    apply_outfit(slot, outfit)
}

pub(crate) fn current_outfit(slot: usize) -> Outfit {
    Outfit {
        choices: core::array::from_fn(|category| selected(slot, category)),
        visibility: PROFILES[slot].visibility.load(Relaxed),
    }
}

pub(crate) fn apply_outfit(slot: usize, outfit: Outfit) -> bool {
    if slots::current() != Some(slot) || !load_for(slot) {
        return false;
    }
    if outfit == current_outfit(slot) {
        return true;
    }
    let Some(_mount) = Mount::open() else {
        return false;
    };
    let profile = &PROFILES[slot];
    let revision = profile.revision.load(Relaxed) + 1;
    let mut data = [0; RECORD_SIZE];
    data[..4].copy_from_slice(b"TMG3");
    data[4..8].copy_from_slice(&revision.to_le_bytes());
    outfit.encode(&mut data[8..BODY_SIZE]);
    let hash = checksum(&data[..BODY_SIZE]);
    data[BODY_SIZE..].copy_from_slice(&hash.to_le_bytes());
    let path = slots::path(STEM, slot, (revision & 1) as usize);
    if !write_record(&path, &data) || read(&path) != Some((revision, outfit)) {
        return false;
    }
    profile.revision.store(revision, Relaxed);
    outfit.apply(profile, true);
    true
}
