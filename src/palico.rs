use alloc::{ffi::CString, format, vec::Vec};
use core::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed};

use crate::{
    BASE, CAT_ACTOR, PLAYER_EQUIP, PLAYER_FLAGS, PLAYER_MODE, STOCK, byte, part_idle, slots, word,
};

mod profile;
pub(crate) use profile::{choose, load_for, selected};

const MANAGER: u32 = 0x188_5468;
const ACTORS: u32 = 28;
const ROSTER_ORDER: u32 = 79_950;
const ROSTER: u32 = 80_184;
const RECORD_SIZE: u32 = 1_376;
const HIRED: u32 = 629;
const ID: u32 = 632;
const NAME: u32 = 1_300;
const ROSTER_SIZE: usize = 84;
const AI_CAT: u8 = CAT_ACTOR | (1 << 1);
const MODEL_PARTS: [u32; 3] = [7, 4, 0];
const FIRST_CATEGORY: usize = crate::CATEGORY_COUNT;

pub(crate) type Key = u64;
pub(crate) const PART_COUNT: usize = MODEL_PARTS.len();

static PREVIEW_KEY: AtomicU64 = AtomicU64::new(0);
static PREVIEW: AtomicU32 = AtomicU32::new(0);
static PREVIEW_PROFILE: AtomicU32 = AtomicU32::new(u32::MAX);
static PENDING: [AtomicU8; ROSTER_SIZE] = [const { AtomicU8::new(0) }; ROSTER_SIZE];

pub(crate) struct Cat {
    pub key: Key,
    pub name: CString,
}

pub(crate) fn category(slot: usize) -> usize {
    FIRST_CATEGORY + slot
}

fn manager() -> u32 {
    word(BASE.load(Relaxed) + MANAGER)
}

fn record(manager: u32, slot: usize) -> u32 {
    manager + ROSTER + RECORD_SIZE * slot as u32
}

fn key(record: u32) -> Key {
    if byte(record + HIRED) == 0 {
        return 0;
    }
    u64::from(word(record + ID)) | u64::from(word(record + ID + 4)) << 32
}

pub(crate) fn roster() -> Vec<Cat> {
    let manager = manager();
    let mut cats = Vec::<Cat>::new();
    if manager == 0 {
        return cats;
    }
    for index in 0..ROSTER_SIZE {
        let slot = usize::from(byte(manager + ROSTER_ORDER + index as u32));
        if slot >= ROSTER_SIZE {
            continue;
        }
        let record = record(manager, slot);
        let key = key(record);
        if key == 0 || cats.iter().any(|cat| cat.key == key) {
            continue;
        }
        let bytes = unsafe { core::slice::from_raw_parts((record + NAME) as *const u8, 32) };
        let end = bytes.iter().position(|&value| value == 0).unwrap_or(32);
        let name = core::str::from_utf8(&bytes[..end]).unwrap_or("?");
        if let Ok(name) = CString::new(format!("{}  {}", cats.len() + 1, name)) {
            cats.push(Cat { key, name });
        }
    }
    cats
}

fn local_actor(player: u32) -> Option<(Key, usize)> {
    let manager = manager();
    if manager == 0
        || !(0..4).any(|slot| word(manager + ACTORS + 4 * slot) == player)
        || byte(player + PLAYER_FLAGS) & AI_CAT != AI_CAT
    {
        return None;
    }
    let offset = word(player + PLAYER_EQUIP).checked_sub(manager + ROSTER)?;
    let slot = (offset / RECORD_SIZE) as usize;
    if slot >= ROSTER_SIZE || !offset.is_multiple_of(RECORD_SIZE) {
        return None;
    }
    let key = key(record(manager, slot));
    (key != 0).then_some((key, slot))
}

pub(crate) fn visible_in_town(key: Key) -> bool {
    let manager = manager();
    manager != 0
        && (0..4).any(|slot| {
            let player = word(manager + ACTORS + 4 * slot);
            player != 0
                && word(player + PLAYER_MODE) == 1
                && local_actor(player).is_some_and(|(owner, _)| owner == key)
        })
}

fn refresh(key_to_update: Key, slot: usize) {
    let manager = manager();
    if manager != 0 {
        if let Some(record_slot) =
            (0..ROSTER_SIZE).find(|&slot| key(record(manager, slot)) == key_to_update)
        {
            PENDING[record_slot].fetch_or(1 << slot, Relaxed);
        }
    }
}

pub(crate) fn preview(key: Key, slot: usize, model: u16) {
    let Some(profile) = slots::current() else {
        return;
    };
    let choice = ((slot as u32 + 1) << 16) | u32::from(model);
    if PREVIEW_PROFILE.load(Relaxed) == profile as u32
        && PREVIEW_KEY.load(Relaxed) == key
        && PREVIEW.load(Relaxed) == choice
    {
        return;
    }
    clear_preview();
    PREVIEW_PROFILE.store(profile as u32, Relaxed);
    PREVIEW_KEY.store(key, Relaxed);
    PREVIEW.store(choice, Relaxed);
    refresh(key, slot);
}

pub(crate) fn clear_preview() {
    let choice = PREVIEW.swap(0, Relaxed);
    if choice != 0 {
        let key = PREVIEW_KEY.load(Relaxed);
        let slot = (choice >> 16) as usize - 1;
        if selected(key, slot) != choice as u16 {
            refresh(key, slot);
        }
    }
}

pub(crate) fn selection_for(player: u32, part: u32) -> Option<(usize, u16)> {
    let slot = MODEL_PARTS
        .iter()
        .position(|&draw_part| draw_part == part)?;
    let (key, _) = local_actor(player)?;
    let profile = slots::current()?;
    let choice = PREVIEW.load(Relaxed);
    let model = if word(player + PLAYER_MODE) == 1
        && PREVIEW_PROFILE.load(Relaxed) == profile as u32
        && PREVIEW_KEY.load(Relaxed) == key
        && choice >> 16 == slot as u32 + 1
    {
        choice as u16
    } else {
        selected(key, slot)
    };
    (model != STOCK).then_some((category(slot), model))
}

pub(crate) fn rendered_category(player: u32, part: u32) -> Option<usize> {
    let slot = MODEL_PARTS
        .iter()
        .position(|&draw_part| draw_part == part)?;
    local_actor(player)?;
    Some(category(slot))
}

pub(crate) fn refresh_flags(player: u32) -> u32 {
    if word(player + PLAYER_MODE) != 1 {
        return 0;
    }
    let Some((_, record_slot)) = local_actor(player) else {
        return 0;
    };
    let pending = &PENDING[record_slot];
    let requested = pending.load(Relaxed);
    let mut ready = 0;
    for (slot, part) in MODEL_PARTS.into_iter().enumerate() {
        let bit = 1 << slot;
        if requested & bit != 0 && part_idle(player, part) {
            ready |= bit;
        }
    }
    pending.fetch_and(!ready, Relaxed);
    u32::from(ready)
}
