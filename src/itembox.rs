use core::{ffi::CStr, ptr::addr_of_mut, sync::atomic::Ordering::Relaxed};

use crate::{BASE, byte, dye, hunter, smithy as appearance, word};

const UPDATE: u32 = 0x71_3db8;
const CLOSE: u32 = 0x71_3cc4;
const HELP: u32 = 0x71_4e34;
const DRAW_LEFT_MENU: u32 = 0x5c_1fa4;
const BOX_STATE: u32 = 64;
const ROOT_CURSOR: u32 = 112;
const SELECTOR: u32 = 300;
const MAX_ROWS: usize = 9;
const MENU_CAPACITY: u32 = 92;
const VISIBLE_ROWS: u32 = 100;
const ROW_NODES: u32 = 0x163_28f0;
const ENTRY: (&CStr, &CStr) = (c"自由幻化", c"Equipment Appearance");
const ENTRY_HELP: (&CStr, &CStr) = (
    c"选择猎人或随从猫的装备外观。",
    c"Change your hunter or Palico equipment look.",
);

#[derive(Clone, Copy)]
struct BoxMenu {
    owner: u32,
    panel: u32,
    stock_rows: usize,
    chinese: bool,
}

const EMPTY: BoxMenu = BoxMenu {
    owner: 0,
    panel: 0,
    stock_rows: 0,
    chinese: false,
};
static mut CURRENT: BoxMenu = EMPTY;

fn context() -> BoxMenu {
    unsafe { *addr_of_mut!(CURRENT) }
}

fn set_context(menu: BoxMenu) {
    unsafe { *addr_of_mut!(CURRENT) = menu };
}

fn chinese_itembox() -> bool {
    let base = BASE.load(Relaxed);
    let strings = word(base + 0x189_9220);
    let lookup: extern "C" fn(u32, u32, u32, u32) -> *const core::ffi::c_char =
        unsafe { core::mem::transmute(base + 0x55_bac0) };
    let label = lookup(strings, 1, 2, 24);
    !label.is_null() && unsafe { CStr::from_ptr(label) }.to_bytes() == c"道具箱".to_bytes()
}

fn set_visible(panel: u32, rows: usize) {
    if word(panel + VISIBLE_ROWS) == rows as u32 {
        return;
    }
    let visible: extern "C" fn(u32, u32) =
        unsafe { core::mem::transmute(BASE.load(Relaxed) + 0x5c_5500) };
    // Let the native nine-row widget show or hide its pre-existing row nodes.
    let capacity = word(panel + MENU_CAPACITY);
    appearance::put32(panel + MENU_CAPACITY, MAX_ROWS as u32);
    visible(panel, rows as u32);
    appearance::put32(panel + MENU_CAPACITY, capacity);
}

fn set_label(panel: u32, node: u32, style: u32, label: &CStr) {
    let text: extern "C" fn(u32, u32, u32, u32) =
        unsafe { core::mem::transmute(BASE.load(Relaxed) + 0x56_ea08) };
    text(panel, node, style, label.as_ptr() as u32);
}

fn draw_row(panel: u32, row: usize, label: &CStr, focused: bool) {
    let base = BASE.load(Relaxed);
    let color: extern "C" fn(u32, u32, u32, u32) -> u32 =
        unsafe { core::mem::transmute(base + 0x55_0354) };
    let paint: extern "C" fn(u32, u32, u32, u32) =
        unsafe { core::mem::transmute(base + 0x56_e6fc) };
    let node = word(base + ROW_NODES + 4 * row as u32);
    set_label(panel, node, 1, label);
    paint(panel, node, 1, color(1, u32::from(focused), 0, 0));
}

fn extend_root(ui: u32) {
    let widgets = word(ui + 52);
    if widgets == 0 {
        return;
    }
    let panel = word(widgets);
    if panel == 0 {
        return;
    }
    let stock_rows = word(panel + MENU_CAPACITY) as usize;
    if !(1..=MAX_ROWS).contains(&stock_rows) {
        return;
    }
    let menu = context();
    let chinese = if menu.owner == ui && menu.panel == panel {
        menu.chinese
    } else {
        chinese_itembox()
    };
    set_context(BoxMenu {
        owner: ui,
        panel,
        stock_rows,
        chinese,
    });
    let selector = ui + SELECTOR;
    let entries = stock_rows + 1;
    if usize::from(appearance::short(selector + 20)) != entries {
        let focus = appearance::selector_index(selector).min(stock_rows - 1);
        appearance::setup_selector(selector, entries.min(MAX_ROWS), entries, focus);
        if stock_rows == MAX_ROWS {
            appearance::help(
                68,
                chinese,
                (
                    c"向右翻页可选自由幻化。",
                    c"Turn right for Equipment Appearance.",
                ),
            );
        }
    }
}

fn restore_root(menu: BoxMenu) {
    let selector = menu.owner + SELECTOR;
    let focus = appearance::selector_index(selector).min(menu.stock_rows - 1);
    appearance::setup_selector(selector, menu.stock_rows, menu.stock_rows, focus);
    appearance::put32(menu.owner + ROOT_CURSOR, focus as u32);
    set_visible(menu.panel, menu.stock_rows);
    set_context(EMPTY);
}

#[forge::hook(offset = 0x71_3db8)]
fn item_box_update(ui: u32) -> u32 {
    if dye::is_carrier(ui) {
        if dye::carrier_ready(ui) {
            return 0;
        }
        let result = original!(ui);
        dye::initialize_carrier(ui);
        return result;
    }
    let hunter = hunter(None).filter(|h| h.in_town && h.weapon < 15);
    let menu = context();
    if menu.owner == ui && word(ui + BOX_STATE) == 1 {
        let (pressed, repeat) = appearance::input();
        if let Some(h) = hunter {
            if appearance::update_box(ui, h, pressed, repeat) {
                return 0;
            }
            if pressed & appearance::CONFIRM != 0
                && appearance::selector_index(ui + SELECTOR) == menu.stock_rows
            {
                appearance::play_sound(1);
                appearance::open_box(ui, h, menu.chinese);
                return 0;
            }
        } else {
            appearance::dismiss_box(ui);
        }
        if hunter.is_none() || pressed & (appearance::CONFIRM | appearance::CANCEL) != 0 {
            restore_root(menu);
        }
    }

    let result = original!(ui);
    if word(ui + BOX_STATE) == 1 && hunter.is_some() {
        extend_root(ui);
    } else if context().owner == ui {
        appearance::dismiss_box(ui);
        set_context(EMPTY);
    }
    result
}

#[forge::hook(offset = 0x71_3cc4)]
fn item_box_close(ui: u32, arg1: u32, arg2: u32) -> u32 {
    if context().owner == ui {
        appearance::dismiss_box(ui);
        set_context(EMPTY);
    }
    original!(ui, arg1, arg2)
}

#[forge::hook(offset = 0x71_4e34)]
fn item_box_help(ui: u32, sub_menu: u32) -> u32 {
    let menu = context();
    if menu.owner == ui
        && word(ui + BOX_STATE) == 1
        && word(ui + ROOT_CURSOR) == menu.stock_rows as u32
    {
        // This extra row has no entry in either stock action table.
        appearance::put32(ui + 852, u32::MAX);
        appearance::help(66, menu.chinese, ENTRY_HELP);
        return 0;
    }
    original!(ui, sub_menu)
}

#[forge::hook(offset = 0x5c_1fa4)]
fn draw_left_menu(panel: u32) -> u32 {
    let result = original!(panel);
    let menu = context();
    if panel != menu.panel
        || menu.owner == 0
        || word(menu.owner + BOX_STATE) != 1
        || appearance::box_dye_active(menu.owner)
    {
        return result;
    }
    let selector = menu.owner + SELECTOR;
    let cursor = usize::from(byte(selector + 13));
    let page = usize::from(appearance::short(selector + 16));

    if let Some(labels) = appearance::box_labels(menu.owner, page * MAX_ROWS) {
        let count = labels.iter().flatten().count();
        set_visible(panel, count);
        let heading = appearance::box_heading(menu.owner)
            .unwrap_or(appearance::localized(menu.chinese, ENTRY));
        set_label(panel, 14, 3, heading);
        for (row, label) in labels.into_iter().enumerate() {
            if let Some(label) = label {
                draw_row(panel, row, label, row == cursor);
            }
        }
    } else if menu.stock_rows < MAX_ROWS {
        set_visible(panel, menu.stock_rows + 1);
        draw_row(
            panel,
            menu.stock_rows,
            appearance::localized(menu.chinese, ENTRY),
            cursor == menu.stock_rows,
        );
    } else if page == 0 {
        set_visible(panel, MAX_ROWS);
        set_label(
            panel,
            14,
            3,
            appearance::localized(menu.chinese, (c"道具箱 1/2", c"Item Box 1/2")),
        );
    } else {
        set_visible(panel, 1);
        set_label(
            panel,
            14,
            3,
            appearance::localized(menu.chinese, (c"道具箱 2/2", c"Item Box 2/2")),
        );
        draw_row(panel, 0, appearance::localized(menu.chinese, ENTRY), true);
    }
    result
}

pub(crate) fn compatible(base: u32) -> bool {
    [
        (UPDATE, 0xe92d_4070),
        (CLOSE, 0xe92d_4830),
        (HELP, 0xe92d_4070),
        (DRAW_LEFT_MENU, 0xe92d_4010),
    ]
    .into_iter()
    .all(|(offset, opcode)| word(base + offset) == opcode)
}

pub(crate) fn install(base: u32) {
    forge::install_hook!(base, item_box_help);
    forge::install_hook!(base, item_box_close);
    forge::install_hook!(base, draw_left_menu);
    forge::install_hook!(base, item_box_update);
}
