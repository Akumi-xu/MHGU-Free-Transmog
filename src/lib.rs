#![no_std]

extern crate alloc;

mod catalog;
mod itembox;
mod keyboard;
mod palico;
mod smithy;
mod storage;

use core::sync::atomic::{AtomicU16, AtomicU32, Ordering::Relaxed};
use log::{error, info};

const UPDATE: u32 = 0x28_61f0;
const REQUEST_MODEL: u32 = 0x28_99fc;
const PLAYER_MANAGER: u32 = 0x188_5b58;
const UI_MANAGER: u32 = 0x189_9458;
const SESSION: u32 = 0x188_ca48;
const PLAYER_EQUIP: u32 = 5060;
const PLAYER_MODE: u32 = 5064;
const PLAYER_FLAGS: u32 = 5068;
const CAT_ACTOR: u8 = 1 << 3;
const MODEL_PARTS: u32 = 9092;
const EQUIP_FLAGS: u32 = 9344;
const PART_LOAD_STATE: u32 = 4984;
const MAIN_WEAPON: u32 = 7;
const SUB_WEAPON: u32 = 8;
const INSECT_GLAIVE: u8 = 13;
const SECOND_PART_TYPES: u32 = 0x3745;

// Appearance categories are weapon types 0–14, then head, chest, arms, waist and legs.
const CATEGORY_COUNT: usize = 20;
const STOCK: u16 = 0;
static BASE: AtomicU32 = AtomicU32::new(0);
static PREVIEW: AtomicU32 = AtomicU32::new(0);
static PREVIEW_OWNER: AtomicU32 = AtomicU32::new(0);
static PENDING: AtomicU32 = AtomicU32::new(0);
static CHOICES: [AtomicU16; CATEGORY_COUNT] = [const { AtomicU16::new(STOCK) }; CATEGORY_COUNT];

#[derive(Clone, Copy)]
struct Hunter {
    address: u32,
    weapon: u8,
    gender: u8,
    in_town: bool,
}

fn word(address: u32) -> u32 {
    unsafe { (address as *const u32).read_volatile() }
}

fn byte(address: u32) -> u8 {
    unsafe { (address as *const u8).read_volatile() }
}

fn hunter(expected: Option<u32>) -> Option<Hunter> {
    let base = BASE.load(Relaxed);
    if base == 0 {
        return None;
    }
    let manager = word(base + PLAYER_MANAGER);
    let session = word(base + SESSION);
    if manager == 0 || session == 0 {
        return None;
    }
    let index = word(session + 48);
    if index >= 4 {
        return None;
    }
    let address = word(manager + 28 + 4 * index);
    if address == 0
        || expected.is_some_and(|player| player != address)
        || byte(address + PLAYER_FLAGS) & CAT_ACTOR != 0
    {
        return None;
    }
    let mode = word(address + PLAYER_MODE);
    if mode > 1 {
        return None;
    }
    equipped_hunter(address, mode == 1)
}

fn equipped_hunter(address: u32, in_town: bool) -> Option<Hunter> {
    let equip = word(address + PLAYER_EQUIP);
    if equip == 0 {
        return None;
    }
    let gender = byte(equip + 1240);
    let weapon = byte(equip + 1236);
    if gender > 1 || weapon >= 15 {
        return None;
    }
    Some(Hunter {
        address,
        weapon,
        gender,
        in_town,
    })
}

fn save_select_hunter(player: u32) -> Option<Hunter> {
    if word(player + PLAYER_MODE) != 2 || byte(player + PLAYER_FLAGS) & CAT_ACTOR != 0 {
        return None;
    }
    let base = BASE.load(Relaxed);
    let players = word(base + PLAYER_MANAGER);
    let ui = word(base + UI_MANAGER);
    if players == 0 || word(players + 44) != player || ui == 0 {
        return None;
    }
    let title = word(ui + 380);
    if title == 0 {
        return None;
    }
    let viewer = word(title + 112);
    // The title menu uses viewer type 2 and camera preset 8 for saved characters.
    // Character creation and the equipment fitting room also use a mode-2 actor.
    if viewer == 0 || word(viewer + 36) != 2 || word(viewer + 40) != 8 {
        return None;
    }
    equipped_hunter(player, false)
}

fn selected(category: usize) -> u16 {
    CHOICES[category].load(Relaxed)
}

fn refresh_category(category: usize) {
    PENDING.fetch_or(
        if category >= 15 {
            1 << (category - 14)
        } else {
            1
        },
        Relaxed,
    );
}

fn preview_model(hunter: Hunter, category: usize, model: u16) {
    PREVIEW_OWNER.store(hunter.address, Relaxed);
    let choice = ((category as u32 + 1) << 16) | u32::from(model);
    if PREVIEW.swap(choice, Relaxed) != choice {
        refresh_category(category);
    }
}

fn clear_preview() {
    let previous = PREVIEW.swap(0, Relaxed);
    if previous != 0 {
        let category = (previous >> 16) as usize - 1;
        if previous as u16 != selected(category) {
            refresh_category(category);
        }
    }
}

fn replace_choices(choices: &[u16; CATEGORY_COUNT], refresh: bool) {
    let weapon = hunter(None).map(|h| usize::from(h.weapon));
    let mut mask = 0;
    for (category, &model) in choices.iter().enumerate() {
        if CHOICES[category].swap(model, Relaxed) == model {
            continue;
        }
        if category >= 15 {
            mask |= 1 << (category - 14);
        } else if Some(category) == weapon {
            mask |= 1;
        }
    }
    if refresh {
        PENDING.fetch_or(mask, Relaxed);
    }
}

fn model_category(part: u32, weapon: u8) -> Option<usize> {
    match part {
        0..=3 => Some(16 + part as usize),
        4 => Some(15),
        MAIN_WEAPON if weapon < 15 => Some(weapon.into()),
        SUB_WEAPON if weapon < 15 && weapon != INSECT_GLAIVE => Some(weapon.into()),
        _ => None,
    }
}

// The model requests use render part order (chest through head), while the equip update takes head first.
fn part_idle(player: u32, part: u32) -> bool {
    let object = word(player + MODEL_PARTS + 4 * part);
    object != 0 && word(object + PART_LOAD_STATE) <= 1
}

fn has_second_part(weapon: u8) -> bool {
    (1..=14).contains(&weapon) && SECOND_PART_TYPES & (1 << (weapon - 1)) != 0
}

#[forge::hook(offset = 0x28_61f0)]
fn update_equipment(player: u32) -> u32 {
    let mut ready = palico::refresh_flags(player);
    if PENDING.load(Relaxed) != 0 {
        if let Some(hunter) = hunter(Some(player)).filter(|h| h.in_town) {
            let requested = PENDING.swap(0, Relaxed);
            for (slot, part) in [7, 4, 0, 1, 2, 3].into_iter().enumerate() {
                let bit = 1 << slot;
                if requested & bit != 0
                    && part_idle(player, part)
                    && (part != MAIN_WEAPON
                        || !has_second_part(hunter.weapon)
                        || part_idle(player, SUB_WEAPON))
                {
                    ready |= bit;
                }
            }
            PENDING.fetch_or(requested & !ready, Relaxed);
        }
    }
    if ready != 0 {
        let flags = (player + EQUIP_FLAGS) as *mut u32;
        unsafe { flags.write_volatile(flags.read_volatile() | ready) };
    }
    original!(player)
}

#[forge::hook(offset = 0x28_99fc)]
fn request_model(player: u32, part: u32, stock_model: u32) -> u32 {
    let override_id = if stock_model != u32::MAX {
        hunter(Some(player))
            .or_else(|| save_select_hunter(player))
            .and_then(|h| {
                let category = model_category(part, h.weapon)?;
                let preview = PREVIEW.load(Relaxed);
                let model = if h.in_town
                    && PREVIEW_OWNER.load(Relaxed) == player
                    && preview >> 16 == category as u32 + 1
                {
                    preview as u16
                } else {
                    selected(category)
                };
                catalog::supports_model(category, model, Some(h.gender)).then_some(u32::from(model))
            })
            .or_else(|| palico::model_for(player, part))
    } else {
        None
    };
    original!(player, part, override_id.unwrap_or(stock_model))
}

#[forge::entry]
fn main() {
    let base = forge::mem::text_addr();
    if word(base + UPDATE) != 0xe92d_4ff0
        || word(base + UPDATE + 4) != 0xe24d_df59
        || word(base + REQUEST_MODEL) != 0xe92d_4070
        || word(base + REQUEST_MODEL + 4) != 0xe1a0_5001
        || !smithy::compatible(base)
        || !itembox::compatible(base)
    {
        error!("[free_transmog] unsupported or modified equipment model functions");
        return;
    }
    BASE.store(base, Relaxed);
    catalog::load_optional_models();
    forge::install_hook!(base, request_model);
    forge::install_hook!(base, update_equipment);
    smithy::install(base);
    itembox::install(base);
    storage::load(false);
    palico::load();
    info!("[free_transmog] native smithy and item box appearance hooks ready");
}
