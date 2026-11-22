use alloc::{ffi::CString, format, string::String, vec::Vec};
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
use core::{ffi::CStr, ptr::addr_of_mut};
use log::info;

use crate::{
    BASE, Hunter, STOCK, byte, catalog::MODELS, clear_preview, hunter, keyboard, palico,
    preview_model, selected, storage, word,
};

const SMITH_UPDATE: u32 = 0x6f_1ae8;
const SMITH_CLOSE: u32 = 0x6f_0c70;
const DIALOG_TEXT: u32 = 0x55_bac0;
const INPUT_MANAGER: u32 = 0x188_c670;
const SELECTOR: u32 = 0x1f64;
const ROWS: u32 = SELECTOR + 14;
const PAGE: u32 = SELECTOR + 16;
const PAGES: u32 = SELECTOR + 18;
const TOTAL: u32 = SELECTOR + 20;
const LIST: u32 = 0x2d14;
const FIRST_LABEL: u32 = LIST + 8;
pub(crate) const CONFIRM: u32 = 0x2000;
pub(crate) const CANCEL: u32 = 0x4000;
const SEARCH: u32 = 0x1000;
const CLEAR_SEARCH: u32 = 0x8000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Layout {
    Smithy,
    ItemBox,
}

impl Layout {
    const fn selector(self) -> u32 {
        match self {
            Self::Smithy => SELECTOR,
            Self::ItemBox => 300,
        }
    }

    const fn page_size(self) -> usize {
        match self {
            Self::Smithy => 7,
            Self::ItemBox => 9,
        }
    }
}

const PARTS: [(&CStr, &CStr); 7] = [
    (c"武器外观", c"Weapon Appearance"),
    (c"头部外观", c"Head Appearance"),
    (c"身体外观", c"Chest Appearance"),
    (c"臂部外观", c"Arms Appearance"),
    (c"腰部外观", c"Waist Appearance"),
    (c"脚部外观", c"Legs Appearance"),
    (c"随从猫", c"Palicoes"),
];
const PALICO_ROW: usize = PARTS.len() - 1;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Parts,
    Cats,
    CatParts,
    Appearances(Target),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Hunter(usize),
    Cat(palico::Key, usize),
}

impl Target {
    fn category(self) -> usize {
        match self {
            Self::Hunter(category) => category,
            Self::Cat(_, slot) => palico::category(slot),
        }
    }

    fn part_label(self, chinese: bool) -> &'static CStr {
        let row = match self {
            Self::Hunter(category) if category >= 15 => category - 14,
            Self::Hunter(_) => 0,
            Self::Cat(_, slot) => slot,
        };
        localized(chinese, PARTS[row])
    }

    fn selected(self) -> u16 {
        match self {
            Self::Hunter(category) => selected(category),
            Self::Cat(key, slot) => palico::selected(key, slot),
        }
    }

    fn choose(self, model: u16) -> bool {
        match self {
            Self::Hunter(category) => storage::choose(category, model),
            Self::Cat(key, slot) => palico::choose(key, slot, model),
        }
    }

    fn can_preview(self) -> bool {
        match self {
            Self::Hunter(_) => true,
            Self::Cat(key, _) => palico::visible_in_town(key),
        }
    }

    fn preview(self, h: Hunter, model: u16) {
        match self {
            Self::Hunter(category) => preview_model(h, category, model),
            Self::Cat(key, slot) if palico::visible_in_town(key) => {
                palico::preview(key, slot, model);
            }
            _ => {}
        }
    }
}

fn clear_previews() {
    clear_preview();
    palico::clear_preview();
}

struct Menu {
    owner: u32,
    layout: Layout,
    player: u32,
    chinese: bool,
    screen: Screen,
    part_row: u8,
    cat_row: usize,
    cat_part_row: usize,
    cats: Vec<palico::Cat>,
    models: Vec<usize>,
    query: String,
    keyboard: u32,
    status: Option<CString>,
    status_index: u32,
    heading: Option<CString>,
    original_list: [u32; 15],
    original_selector: [u32; 7],
}

static mut MENU: Menu = Menu {
    owner: 0,
    layout: Layout::Smithy,
    player: 0,
    chinese: false,
    screen: Screen::Parts,
    part_row: 0,
    cat_row: 0,
    cat_part_row: 0,
    cats: Vec::new(),
    models: Vec::new(),
    query: String::new(),
    keyboard: 0,
    status: None,
    status_index: 72,
    heading: None,
    original_list: [0; 15],
    original_selector: [0; 7],
};
static HELP_TEXT: AtomicU32 = AtomicU32::new(0);

pub(crate) fn short(address: u32) -> u16 {
    unsafe { (address as *const u16).read_volatile() }
}

pub(crate) fn put8(address: u32, value: u8) {
    unsafe { (address as *mut u8).write_volatile(value) };
}

pub(crate) fn put16(address: u32, value: u16) {
    unsafe { (address as *mut u16).write_volatile(value) };
}

pub(crate) fn put32(address: u32, value: u32) {
    unsafe { (address as *mut u32).write_volatile(value) };
}

fn row_index(ui: u32) -> usize {
    selector_index(ui + SELECTOR)
}

pub(crate) fn selector_index(selector: u32) -> usize {
    usize::from(byte(selector + 13))
        + usize::from(byte(selector + 14)) * usize::from(short(selector + 16))
}

pub(crate) fn input() -> (u32, u32) {
    let input = word(BASE.load(Relaxed) + INPUT_MANAGER);
    if input == 0 {
        return (0, 0);
    }
    let pressed = word(input + 0x6bfc);
    (pressed, pressed | word(input + 0x6c34))
}

pub(crate) fn localized(chinese: bool, pair: (&'static CStr, &'static CStr)) -> &'static CStr {
    if chinese { pair.0 } else { pair.1 }
}

fn chinese_smithy(ui: u32) -> bool {
    let label = word(ui + FIRST_LABEL);
    if label == 0 {
        return false;
    }
    let label = unsafe { CStr::from_ptr(label as *const _) };
    label
        .to_str()
        .is_ok_and(|text| text.contains("生产") || text.contains("生產"))
}

fn write_label(ui: u32, row: usize, label: Option<&CStr>) {
    let entry = ui + LIST + 4 + 8 * row as u32;
    put32(entry, u32::from(label.is_some()));
    put32(entry + 4, label.unwrap_or(c"").as_ptr() as u32);
}

fn install_top_row(ui: u32) {
    if byte(ui + ROWS) != 5 {
        put16(ui + PAGE, 0);
    }
    put8(ui + ROWS, 5);
    put16(ui + PAGES, 1);
    put16(ui + TOTAL, 5);
    put16(ui + LIST, 9);
    write_label(
        ui,
        4,
        Some(localized(
            chinese_smithy(ui),
            (c"自由幻化", c"Equipment Appearance"),
        )),
    );
}

pub(crate) fn setup_selector(selector: u32, page_size: usize, entries: usize, focus: usize) {
    let base = BASE.load(Relaxed);
    let start: extern "C" fn(u32, u32, u32, u32) =
        unsafe { core::mem::transmute(base + 0x54_edec) };
    let count: extern "C" fn(u32, u32, u32) = unsafe { core::mem::transmute(base + 0x54_ee34) };
    start(selector, page_size as u32, 1, 0);
    count(selector, entries as u32, 3);
    put8(selector + 13, (focus % page_size) as u8);
    put16(selector + 16, (focus / page_size) as u16);
}

pub(crate) fn play_sound(event: u32) {
    let function: extern "C" fn(u32, u32) =
        unsafe { core::mem::transmute(BASE.load(Relaxed) + 0x54_f260) };
    function(0, event);
}

pub(crate) fn help(index: u32, chinese: bool, pair: (&'static CStr, &'static CStr)) {
    help_text(index, localized(chinese, pair));
}

fn help_text(index: u32, text: &CStr) {
    let show: extern "C" fn(u32, u32, u32, u32, u32, u32, u32) =
        unsafe { core::mem::transmute(BASE.load(Relaxed) + 0x65_e5bc) };
    HELP_TEXT.store(text.as_ptr() as u32, Relaxed);
    show(4, 1, 14, index, 0, 0, 0);
    HELP_TEXT.store(0, Relaxed);
}

impl Menu {
    fn open(&mut self, ui: u32, h: Hunter, layout: Layout, chinese: bool) {
        self.owner = ui;
        self.layout = layout;
        self.player = h.address;
        self.chinese = chinese;
        if layout == Layout::Smithy {
            for (i, value) in self.original_list.iter_mut().enumerate() {
                *value = word(ui + LIST + 4 * i as u32);
            }
        }
        for (i, value) in self.original_selector.iter_mut().enumerate() {
            *value = word(ui + layout.selector() + 8 + 4 * i as u32);
        }
        self.part_row = 0;
        self.cat_row = 0;
        self.parts();
        info!(
            "[free_transmog] opened native {} appearance menu",
            if layout == Layout::Smithy {
                "smithy"
            } else {
                "item box"
            }
        );
    }

    fn setup_page(&self, entries: usize, focus: usize) {
        setup_selector(
            self.owner + self.layout.selector(),
            self.layout.page_size(),
            entries,
            focus,
        );
        if self.layout == Layout::Smithy {
            // Stock text-only layout without the fixed weapon-category icons.
            put16(self.owner + LIST, 9);
            put16(self.owner + LIST + 2, 0);
        }
    }

    fn parts(&mut self) {
        self.screen = Screen::Parts;
        self.heading = None;
        self.setup_page(PARTS.len(), usize::from(self.part_row));
        self.draw();
        help(
            63,
            self.chinese,
            (c"选择要幻化的装备部位。", c"Choose an equipment slot."),
        );
    }

    fn cats(&mut self) {
        self.screen = Screen::Cats;
        self.heading = None;
        self.setup_page(self.cats.len(), self.cat_row);
        self.draw();
        help(69, self.chinese, (c"选择随从猫。", c"Choose a Palico."));
    }

    fn cat_parts(&mut self) {
        self.screen = Screen::CatParts;
        self.heading = None;
        self.setup_page(palico::PART_COUNT, self.cat_part_row);
        self.draw();
        help(
            63,
            self.chinese,
            (c"选择要幻化的装备部位。", c"Choose an equipment slot."),
        );
    }

    fn appearances(&mut self, h: Hunter, target: Target) {
        self.screen = Screen::Appearances(target);
        self.filter(h, target, String::new());
    }

    fn filter(&mut self, h: Hunter, target: Target, query: String) {
        // Japanese and Chinese names can be entered with full-width Latin characters.
        let normalized: String = query
            .chars()
            .map(|character| match character {
                '\u{3000}' => ' ',
                '\u{ff01}'..='\u{ff5e}' => char::from_u32(character as u32 - 0xfee0).unwrap(),
                _ => character,
            })
            .collect();
        let normalized = normalized.trim();
        let group = MODELS[target.category()];
        let mut matches: Vec<_> = group
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| {
                (entry.visible_to(h.gender) && entry.matches(normalized)).then_some(index)
            })
            .collect();
        if matches.is_empty() {
            play_sound(3);
        }
        matches.sort_unstable_by_key(|&index| (group[index].order, index));
        self.query = if normalized.is_empty() {
            String::new()
        } else {
            query
        };
        self.models = matches;
        let current = target.selected();
        let focus = self
            .models
            .iter()
            .position(|&index| group[index].model == current)
            .map_or(
                usize::from(!self.query.is_empty() && !self.models.is_empty()),
                |index| index + 1,
            );
        self.setup_page(self.models.len() + 1, focus);
        self.draw();
        self.appearance_help(target);
    }

    fn appearance_help(&mut self, target: Target) {
        let selector = self.owner + self.layout.selector();
        let page = short(selector + 16) + 1;
        let pages = short(selector + 18).max(1);
        let part = target.part_label(self.chinese).to_str().unwrap_or("");
        self.heading = CString::new(format!("{part} {page}/{pages}")).ok();
        let status = match (self.chinese, self.query.is_empty(), target.can_preview()) {
            (true, true, true) => "X 搜索　左右翻页　选中预览，确认应用",
            (true, true, false) => "X 搜索　左右翻页　确认后随从出场时显示",
            (true, false, _) => "X 重新搜索　Y 清除筛选　左右翻页",
            (false, true, true) => "X Search   Left/Right Page   Confirm to apply",
            (false, true, false) => "X Search   Left/Right Page   Apply for next deployment",
            (false, false, _) => "X Search again   Y Clear filter   Left/Right Page",
        };
        if let Ok(status) = CString::new(status) {
            self.status = Some(status);
            self.status_index ^= 1;
            help_text(self.status_index, self.status.as_deref().unwrap());
        }
    }

    fn draw(&self) {
        if self.layout == Layout::Smithy {
            let start = usize::from(short(self.owner + PAGE)) * self.layout.page_size();
            for row in 0..self.layout.page_size() {
                write_label(self.owner, row, self.label(start + row));
            }
        }
    }

    fn label(&self, index: usize) -> Option<&CStr> {
        match self.screen {
            Screen::Parts => PARTS.get(index).map(|&pair| localized(self.chinese, pair)),
            Screen::Cats => self.cats.get(index).map(|cat| cat.name.as_c_str()),
            Screen::CatParts => PARTS[..palico::PART_COUNT]
                .get(index)
                .map(|&pair| localized(self.chinese, pair)),
            Screen::Appearances(_) if index == 0 && self.models.is_empty() => Some(localized(
                self.chinese,
                (c"没有匹配的外观", c"No matching looks"),
            )),
            Screen::Appearances(_) if index == 0 => Some(localized(
                self.chinese,
                (c"还原装备外观", c"Restore Equipment Look"),
            )),
            Screen::Appearances(target) => self.models.get(index - 1).map(|&model| {
                let entry = &MODELS[target.category()][model];
                localized(self.chinese, (entry.zh, entry.en))
            }),
        }
    }

    fn restore(&mut self) {
        let ui = self.owner;
        if self.layout == Layout::Smithy {
            for (i, &value) in self.original_list.iter().enumerate() {
                put32(ui + LIST + 4 * i as u32, value);
            }
        }
        for (i, &value) in self.original_selector.iter().enumerate() {
            put32(ui + self.layout.selector() + 8 + 4 * i as u32, value);
        }
        self.discard();
        help(
            66,
            self.chinese,
            (
                c"选择猎人或随从猫的装备外观。",
                c"Change your hunter or Palico equipment look.",
            ),
        );
    }

    fn discard(&mut self) {
        self.owner = 0;
        self.keyboard = 0;
        clear_previews();
    }

    fn tick(&mut self, h: Hunter, pressed: u32, repeat: u32) {
        let ui = self.owner;
        if let Screen::Appearances(target) = self.screen {
            if self.keyboard != 0 {
                if let Some(result) = keyboard::result(self.keyboard) {
                    self.keyboard = 0;
                    if let Some(query) = result {
                        self.filter(h, target, query);
                    } else {
                        self.appearance_help(target);
                    }
                }
                return;
            }
            if pressed & SEARCH != 0 {
                if let Ok(initial) = CString::new(self.query.as_bytes()) {
                    if let Some(manager) = keyboard::open(&initial) {
                        clear_previews();
                        self.keyboard = manager;
                        help(
                            75,
                            self.chinese,
                            (
                                c"输入外观名称。回车确认，Esc 取消。",
                                c"Enter an appearance name. Enter confirms, Esc cancels.",
                            ),
                        );
                    }
                }
                return;
            }
            if pressed & CLEAR_SEARCH != 0 && !self.query.is_empty() {
                clear_previews();
                self.filter(h, target, String::new());
                return;
            }
        }
        if pressed & CANCEL != 0 {
            play_sound(2);
            match self.screen {
                Screen::Parts => self.restore(),
                Screen::Cats => self.parts(),
                Screen::CatParts => self.cats(),
                Screen::Appearances(Target::Hunter(_)) => {
                    clear_previews();
                    self.parts();
                }
                Screen::Appearances(Target::Cat(_, _)) => {
                    clear_previews();
                    self.cat_parts();
                }
            }
            return;
        }
        let move_cursor: extern "C" fn(u32, u32) -> u32 =
            unsafe { core::mem::transmute(BASE.load(Relaxed) + 0x54_ee98) };
        let selector = ui + self.layout.selector();
        if pressed & CONFIRM == 0 && move_cursor(selector, repeat) != 0 {
            self.draw();
            if let Screen::Appearances(target) = self.screen {
                self.appearance_help(target);
            }
        }
        let row = selector_index(selector);
        match self.screen {
            Screen::Parts if pressed & CONFIRM != 0 && row == PALICO_ROW => {
                self.cats = palico::roster();
                if self.cats.is_empty() {
                    play_sound(3);
                    help(
                        71,
                        self.chinese,
                        (c"还没有雇用随从猫。", c"No hired Palicoes."),
                    );
                    return;
                }
                palico::load();
                self.part_row = row as u8;
                self.cat_row = self.cat_row.min(self.cats.len() - 1);
                play_sound(1);
                self.cats();
            }
            Screen::Parts if pressed & CONFIRM != 0 && row < PARTS.len() => {
                let category = if row == 0 {
                    usize::from(h.weapon)
                } else {
                    14 + row
                };
                if row == 0 && (category >= 15 || MODELS[category].is_empty()) {
                    play_sound(3);
                    return;
                }
                self.part_row = row as u8;
                play_sound(1);
                self.appearances(h, Target::Hunter(category));
            }
            Screen::Cats if pressed & CONFIRM != 0 && row < self.cats.len() => {
                self.cat_row = row;
                self.cat_part_row = 0;
                play_sound(1);
                self.cat_parts();
            }
            Screen::CatParts if pressed & CONFIRM != 0 && row < palico::PART_COUNT => {
                self.cat_part_row = row;
                play_sound(1);
                self.appearances(h, Target::Cat(self.cats[self.cat_row].key, row));
            }
            Screen::Appearances(target) => {
                if self.models.is_empty() {
                    return;
                }
                let model = if row == 0 {
                    STOCK
                } else {
                    let Some(&index) = self.models.get(row - 1) else {
                        return;
                    };
                    MODELS[target.category()][index].model
                };
                if pressed & CONFIRM != 0 {
                    if target.choose(model) {
                        clear_previews();
                        play_sound(1);
                        help(65, self.chinese, (c"外观已应用。", c"Appearance applied."));
                    } else {
                        play_sound(3);
                        help(
                            67,
                            self.chinese,
                            (c"无法保存幻化。", c"Could not save the appearance."),
                        );
                    }
                } else if model != target.selected() {
                    target.preview(h, model);
                } else {
                    clear_previews();
                }
            }
            _ => {}
        }
    }
}

pub(crate) fn open_box(ui: u32, h: Hunter, chinese: bool) {
    storage::load(true);
    let menu = unsafe { &mut *addr_of_mut!(MENU) };
    menu.open(ui, h, Layout::ItemBox, chinese);
}

pub(crate) fn update_box(ui: u32, h: Hunter, pressed: u32, repeat: u32) -> bool {
    let menu = unsafe { &mut *addr_of_mut!(MENU) };
    if menu.owner != ui || menu.layout != Layout::ItemBox {
        return false;
    }
    if menu.player != h.address {
        menu.restore();
        return false;
    }
    menu.tick(h, pressed, repeat);
    true
}

pub(crate) fn box_labels(ui: u32, first: usize) -> Option<[Option<&'static CStr>; 9]> {
    let menu = unsafe { &*core::ptr::addr_of!(MENU) };
    (menu.owner == ui && menu.layout == Layout::ItemBox)
        .then(|| core::array::from_fn(|row| menu.label(first + row)))
}

pub(crate) fn box_heading(ui: u32) -> Option<&'static CStr> {
    let menu = unsafe { &*core::ptr::addr_of!(MENU) };
    if menu.owner == ui && menu.layout == Layout::ItemBox {
        return menu.heading.as_deref();
    }
    None
}

pub(crate) fn dismiss_box(ui: u32) {
    let menu = unsafe { &mut *addr_of_mut!(MENU) };
    if menu.owner == ui && menu.layout == Layout::ItemBox {
        menu.discard();
    }
}

#[forge::hook(offset = 0x6f_1ae8)]
fn smith_update(ui: u32) -> u32 {
    let (pressed, repeat) = input();
    let local = hunter(None).filter(|h| h.in_town);
    let state = byte(ui + 4);
    let top_row = row_index(ui);
    {
        // The original update may call the close hook, so release this borrow before calling it.
        let menu = unsafe { &mut *addr_of_mut!(MENU) };
        if menu.owner == ui {
            if let Some(h) = local.filter(|h| h.address == menu.player && state == 1) {
                menu.tick(h, pressed, repeat);
                return 0;
            }
            menu.discard();
        }
        if state == 1 && top_row == 4 && pressed & CONFIRM != 0 {
            if let Some(h) = local {
                play_sound(1);
                storage::load(true);
                menu.open(ui, h, Layout::Smithy, chinese_smithy(ui));
                return 0;
            }
        }
    }
    let result = original!(ui);
    if byte(ui + 4) == 1 && local.is_some() {
        install_top_row(ui);
        if row_index(ui) == 4 && top_row != 4 {
            help(
                66,
                chinese_smithy(ui),
                (
                    c"选择猎人或随从猫的装备外观。",
                    c"Change your hunter or Palico equipment look.",
                ),
            );
        }
    }
    result
}

#[forge::hook(offset = 0x6f_0c70)]
fn smith_close(ui: u32) -> u32 {
    {
        let menu = unsafe { &mut *addr_of_mut!(MENU) };
        if menu.owner == ui {
            menu.discard();
        }
    }
    original!(ui)
}

#[forge::hook(offset = 0x55_bac0)]
fn dialog_text(manager: u32, category: u32, group: u32, index: u32) -> u32 {
    let replacement = HELP_TEXT.load(Relaxed);
    if replacement != 0 && category == 1 && group == 14 && (63..=75).contains(&index) {
        return replacement;
    }
    original!(manager, category, group, index)
}

pub(crate) fn compatible(base: u32) -> bool {
    [
        (SMITH_UPDATE, 0xe92d_41f0),
        (SMITH_CLOSE, 0xe92d_4800),
        (DIALOG_TEXT, 0xe92d_4070),
    ]
    .into_iter()
    .all(|(address, instruction)| word(base + address) == instruction)
}

pub(crate) fn install(base: u32) {
    forge::install_hook!(base, smith_close);
    forge::install_hook!(base, dialog_text);
    forge::install_hook!(base, smith_update);
}
