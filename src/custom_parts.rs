use core::sync::atomic::Ordering::Relaxed;

use crate::catalog::custom::{self, CLOTH, COLLISION, MODEL, SETTINGS};
use crate::smithy::put32;
use crate::{BASE, CATEGORY_COUNT, SUB_WEAPON, model_category, palico, rendered_hunter, word};

const PREPARE_PART: u32 = 0x28_8d10;
const SET_MODEL: u32 = 0x30_71f8;
const SET_CLOTH: u32 = 0x30_7238;
const SET_COLLISION: u32 = 0x30_7278;
const RELEASE_RESOURCE: u32 = 0x88_7660;
const RESOURCE_MANAGER: u32 = 0x212_6a64;
const REQUESTED_MODEL: u32 = 4988;
const HELM_SETTINGS: u32 = 9128;
const CAT_BODY_SETTINGS: u32 = 9132;

pub(crate) fn install(base: u32) {
    if word(base + PREPARE_PART) == 0xe92d_4ff0
        && word(base + PREPARE_PART + 4) == 0xe24d_d004
        && [SET_MODEL, SET_CLOTH, SET_COLLISION]
            .iter()
            .all(|&offset| word(base + offset) == 0xe92d_4830)
        && word(base + RELEASE_RESOURCE) == 0xe1a0_1000
        && custom::load()
    {
        forge::install_hook!(base, prepare_part);
    }
}

#[forge::hook(offset = 0x28_8d10)]
fn prepare_part(player: u32, part: u32, object: u32) -> u32 {
    let owner = rendered_hunter(player)
        .and_then(|hunter| Some((model_category(part, hunter.weapon)?, hunter.gender)))
        .or_else(|| palico::rendered_category(player, part).map(|category| (category, 0)));
    let requested = word(object + REQUESTED_MODEL);
    let Some((category, resources)) = owner.and_then(|(category, gender)| {
        let model = u16::try_from(requested).ok()?;
        Some((category, custom::resources(category, model, gender)?))
    }) else {
        return original!(player, part, object);
    };

    let base = BASE.load(Relaxed);
    let model_path = resources.models[usize::from(part == SUB_WEAPON)];
    let model = find_resource(base, model_path, MODEL);
    // The archive has loaded, but the original model-number tables contain no
    // index for it. Use the native default for ancillary lookups, then bind
    // the resources from this ARC before the next state assembles the model.
    put32(object + REQUESTED_MODEL, 0);
    let result = original!(player, part, object);
    if model_path != 0 && model == 0 {
        log::warn!("[free_transmog] could not bind model {requested} in category {category}");
        return result;
    }
    put32(object + REQUESTED_MODEL, requested);
    bind(base, object, SET_MODEL, model);
    bind(
        base,
        object,
        SET_CLOTH,
        find_resource(base, resources.cloth, CLOTH),
    );
    bind(
        base,
        object,
        SET_COLLISION,
        find_resource(base, resources.collision, COLLISION),
    );

    let settings_slot = match part {
        4 => HELM_SETTINGS,
        0 if category >= CATEGORY_COUNT => CAT_BODY_SETTINGS,
        _ => return result,
    };
    let slot = player + settings_slot;
    let settings = find_resource(base, resources.settings, SETTINGS);
    release(base, word(slot));
    put32(slot, settings);
    result
}

fn find_resource(base: u32, path: u32, kind: u32) -> u32 {
    if path == 0 {
        return 0;
    }
    let manager = word(base + RESOURCE_MANAGER);
    let entry = word(word(manager) + 56);
    let find: extern "C" fn(u32, u32, u32, u32) -> u32 = unsafe { core::mem::transmute(entry) };
    find(manager, entry, path, kind)
}

fn bind(base: u32, object: u32, offset: u32, resource: u32) {
    let set: extern "C" fn(u32, u32) -> u32 = unsafe { core::mem::transmute(base + offset) };
    set(object, resource);
    release(base, resource);
}

fn release(base: u32, resource: u32) {
    if resource != 0 {
        let release: extern "C" fn(u32) = unsafe { core::mem::transmute(base + RELEASE_RESOURCE) };
        release(resource);
    }
}
