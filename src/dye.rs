use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use crate::{BASE, UI_MANAGER, byte, smithy::put32, word};

const INIT_PIGMENT: u32 = 0x72_91cc;
const UPDATE_PIGMENT: u32 = 0x71_e780;
const CLOSE_PIGMENT: u32 = 0x71_d1e0;
const OPEN_BOX: u32 = 0x55_e854;
const CLOSE_UI: u32 = 0x65_c9d4;
const VILLAGE: u32 = 0x189_79f0;
const INPUT_MANAGER: u32 = 0x188_c670;
const SHOW_CHILD: u32 = 0x65_cba0;
const HIDE_CHILD: u32 = 0x65_cc0c;
const CREATE_LOOK_KIND: u32 = 148;
const PIGMENT_STATE: u32 = 152;
const PIGMENT_SLOT: u32 = 236;
const BOX_UI: u32 = 352;
const BOX_STATE: u32 = 64;
const SMITHY_PANELS: [u32; 3] = [0, 1, 4];
static CARRIER: AtomicU32 = AtomicU32::new(0);
static CARRIER_READY: AtomicU32 = AtomicU32::new(0);
static ENABLED: AtomicBool = AtomicBool::new(false);

pub(crate) fn enabled() -> bool {
    ENABLED.load(Relaxed)
}

pub(crate) fn init(base: u32, box_ready: bool) {
    let compatible = box_ready
        && [
            (INIT_PIGMENT, 0xe92d_4ff0),
            (UPDATE_PIGMENT, 0xe92d_41f0),
            (CLOSE_PIGMENT, 0xe92d_4010),
            (OPEN_BOX, 0xe92d_4070),
            (CLOSE_UI, 0xe92d_4070),
            (SHOW_CHILD, 0xe92d_4010),
            (HIDE_CHILD, 0xe92d_4010),
        ]
        .into_iter()
        .all(|(offset, opcode)| word(base + offset) == opcode);
    ENABLED.store(compatible, Relaxed);
    if !compatible {
        log::warn!("[free_transmog] armor pigment disabled: item box or pigment menu has changed");
    }
}

pub(crate) fn open(box_ui: u32) {
    put32(box_ui + CREATE_LOOK_KIND, 4);
    put32(box_ui + PIGMENT_STATE, 0);
    put32(box_ui + PIGMENT_SLOT, 0);
    let init: extern "C" fn(u32, u32, u32) =
        unsafe { core::mem::transmute(BASE.load(Relaxed) + INIT_PIGMENT) };
    init(box_ui, 0, 0);
    child_visibility(box_ui, 0, false);
}

pub(crate) fn update(box_ui: u32, rotating: bool) -> bool {
    let base = BASE.load(Relaxed);
    let update: extern "C" fn(u32) -> u32 = unsafe { core::mem::transmute(base + UPDATE_PIGMENT) };
    let kept = [27636, 27644, 27700];
    let input = if rotating {
        word(base + INPUT_MANAGER)
    } else {
        0
    };
    let mut original = [0; 3];
    if input != 0 {
        for (i, offset) in kept.into_iter().enumerate() {
            original[i] = word(input + offset);
            put32(input + offset, original[i] & !0xa0);
        }
    }
    let active = update(box_ui) != 0;
    if input != 0 {
        for (i, offset) in kept.into_iter().enumerate() {
            put32(input + offset, original[i]);
        }
    }
    if active {
        return true;
    }
    let close: extern "C" fn(u32) =
        unsafe { core::mem::transmute(BASE.load(Relaxed) + CLOSE_PIGMENT) };
    close(box_ui);
    false
}

pub(crate) fn open_for_smithy(smithy: u32) -> Option<u8> {
    let base = BASE.load(Relaxed);
    let manager = word(base + UI_MANAGER);
    let village = word(base + VILLAGE);
    if manager == 0 || village == 0 || word(manager + BOX_UI) != 0 {
        return None;
    }
    let mode = word(village + 480);
    let pending_mode = word(village + 484);
    let open_box: extern "C" fn(u32, u32, u32, u32, u32) -> u32 =
        unsafe { core::mem::transmute(base + OPEN_BOX) };
    // The outside-box variant owns the stock color widgets without
    // changing the village NPC/camera state used by the smithy.
    open_box(manager, 0, 0, 0, 1);
    put32(village + 480, mode);
    put32(village + 484, pending_mode);
    let box_ui = word(manager + BOX_UI);
    if box_ui == 0 {
        return None;
    }
    CARRIER.store(box_ui, Relaxed);
    CARRIER_READY.store(0, Relaxed);
    let mut visible = 0;
    let children = word(smithy + 52);
    if children == 0 {
        return Some(0);
    }
    for (bit, panel) in SMITHY_PANELS.into_iter().enumerate() {
        let child = word(children + 4 * panel);
        if child != 0 && byte(child + 24) != 0 {
            visible |= 1 << bit;
            child_visibility(smithy, panel, false);
        }
    }
    Some(visible)
}

pub(crate) fn is_carrier(ui: u32) -> bool {
    CARRIER.load(Relaxed) == ui
}

pub(crate) fn carrier_ready(ui: u32) -> bool {
    CARRIER_READY.load(Relaxed) == ui
}

pub(crate) fn initialize_carrier(ui: u32) {
    if word(ui + BOX_STATE) == 1 {
        open(ui);
        CARRIER_READY.store(ui, Relaxed);
    }
}

pub(crate) fn update_carrier(rotating: bool) -> bool {
    let ui = CARRIER.load(Relaxed);
    if ui == 0 {
        return false;
    }
    !carrier_ready(ui) || update(ui, rotating)
}

pub(crate) fn close_carrier(smithy: u32, panels: u8) {
    let ui = CARRIER.swap(0, Relaxed);
    if ui != 0 {
        CARRIER_READY.store(0, Relaxed);
        let close: extern "C" fn(u32) =
            unsafe { core::mem::transmute(BASE.load(Relaxed) + CLOSE_UI) };
        close(ui);
    }
    for (bit, panel) in SMITHY_PANELS.into_iter().enumerate() {
        if panels & (1 << bit) != 0 {
            child_visibility(smithy, panel, true);
        }
    }
}

fn child_visibility(owner: u32, child: u32, show: bool) {
    let set: extern "C" fn(u32, u32) = unsafe {
        core::mem::transmute(BASE.load(Relaxed) + if show { SHOW_CHILD } else { HIDE_CHILD })
    };
    set(owner, child);
}
