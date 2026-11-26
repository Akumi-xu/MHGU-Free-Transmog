use alloc::{borrow::ToOwned, ffi::CString, format, string::String, vec::Vec};
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
use core::{ffi::CStr, ptr::addr_of_mut};
use log::info;

use crate::{
    BASE, EMPTY_LOOK, Hunter, STOCK, Visibility, WEAPON_COUNT, byte, catalog, clear_preview, dye,
    hunter, keyboard, native_fusion, palico, preview_camera, preview_model, selected, sets,
    storage, visibility, word,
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
const RESTORE_LOOK: u32 = 0x400;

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

const PARTS: [(&CStr, &CStr); 9] = [
    (c"武器外观", c"Weapon Appearance"),
    (c"头部外观", c"Head Appearance"),
    (c"身体外观", c"Chest Appearance"),
    (c"臂部外观", c"Arms Appearance"),
    (c"腰部外观", c"Waist Appearance"),
    (c"脚部外观", c"Legs Appearance"),
    (c"随从猫", c"Palicoes"),
    (c"幻化组合", c"Appearance Sets"),
    (c"猎虫外观", c"Kinsect Appearance"),
];
const PALICO_ROW: usize = 6;
const SETS_ROW: usize = 7;
const KINSECT_ROW: usize = 8;
const DYE_LABEL: (&CStr, &CStr) = (c"防具上色", c"Armor Pigment");
const FUSION_LABEL: (&CStr, &CStr) = (c"原生装备幻化", c"Native Equipment Fusion");
const APPLY_SET: (&CStr, &CStr) = (c"应用组合", c"Apply Set");
const SAVE_SET: (&CStr, &CStr) = (c"保存当前幻化", c"Save Current Appearance");

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Parts,
    Cats,
    CatParts,
    Sets,
    SetActions,
    Appearances(Target),
    WeaponHide(Target),
    Dye,
    Confirm(Action),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Look {
        target: Target,
        selection: u16,
        row: usize,
    },
    HideWeapon(Target, Visibility),
    Set,
}

const ANSWERS: [(&CStr, &CStr); 2] = [(c"是", c"Yes"), (c"否", c"No")];
const WEAPON_HIDE_MODES: [(&CStr, &CStr); 3] = [
    (c"始终显示", c"Always Show"),
    (c"一直隐藏", c"Always Hide"),
    (c"仅收起时隐藏", c"Hide While Sheathed"),
];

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

    fn is_hunter_weapon(self) -> bool {
        matches!(self, Self::Hunter(category) if category < WEAPON_COUNT && category != crate::KINSECT)
    }

    fn has_weapon_hide_row(self) -> bool {
        self.is_hunter_weapon() && crate::WEAPON_HIDING.load(Relaxed)
    }

    fn first_catalog_row(self) -> usize {
        if self == Self::Hunter(crate::KINSECT)
            || (self.is_hunter_weapon() && !self.has_weapon_hide_row())
        {
            1
        } else {
            2
        }
    }

    fn part_label(self, chinese: bool) -> &'static CStr {
        let row = match self {
            Self::Hunter(crate::KINSECT) => KINSECT_ROW,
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
    set_row: usize,
    sets: Option<sets::Library>,
    set_labels: Vec<CString>,
    cats: Vec<palico::Cat>,
    models: Vec<catalog::MenuAppearance>,
    query: String,
    keyboard: u32,
    dye_parent_panels: u8,
    skip_preview: Option<usize>,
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
    set_row: 0,
    sets: None,
    set_labels: Vec::new(),
    cats: Vec::new(),
    models: Vec::new(),
    query: String::new(),
    keyboard: 0,
    dye_parent_panels: 0,
    skip_preview: None,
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
        preview_camera::open(h.address, layout == Layout::ItemBox);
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

    fn appearance_part_count(&self) -> usize {
        KINSECT_ROW
            + usize::from(
                hunter(Some(self.player)).is_some_and(|h| h.weapon == crate::INSECT_GLAIVE),
            )
    }

    fn part_count(&self) -> usize {
        self.appearance_part_count()
            + usize::from(dye::enabled())
            + usize::from(self.has_native_fusion())
    }

    fn has_native_fusion(&self) -> bool {
        self.layout == Layout::Smithy && native_fusion::enabled()
    }

    fn fusion_row(&self) -> Option<usize> {
        self.has_native_fusion()
            .then(|| self.appearance_part_count() + usize::from(dye::enabled()))
    }

    fn parts(&mut self) {
        self.screen = Screen::Parts;
        self.heading = None;
        self.setup_page(self.part_count(), usize::from(self.part_row));
        self.parts_heading();
        self.draw();
        help(
            63,
            self.chinese,
            (
                c"选择装备部位。左右翻页，右摇杆旋转预览。",
                c"Choose a slot. Left/Right changes page, right stick rotates preview.",
            ),
        );
    }

    fn parts_heading(&mut self) {
        let selector = self.owner + self.layout.selector();
        let pages = short(selector + 18);
        if self.layout == Layout::ItemBox && pages > 1 {
            let page = short(selector + 16) + 1;
            let title = if self.chinese {
                "自由幻化"
            } else {
                "Equipment Appearance"
            };
            self.heading = CString::new(format!("{title} {page}/{pages}")).ok();
        }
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

    fn show_sets(&mut self) {
        let library = self.sets.as_ref().unwrap();
        let empty = if self.chinese { "空槽" } else { "Empty" };
        self.set_labels = (0..sets::COUNT)
            .map(|slot| {
                let label = library
                    .name(slot)
                    .and_then(|name| name.to_str().ok())
                    .unwrap_or(empty);
                CString::new(format!("{:02}  {label}", slot + 1)).unwrap()
            })
            .collect();
        self.screen = Screen::Sets;
        self.heading = Some(localized(self.chinese, PARTS[SETS_ROW]).to_owned());
        self.setup_page(sets::COUNT, self.set_row);
        self.draw();
        help(
            69,
            self.chinese,
            (
                c"选择一个猎人幻化组合。",
                c"Choose a hunter appearance set.",
            ),
        );
    }

    fn show_set_actions(&mut self) {
        self.screen = Screen::SetActions;
        self.heading = Some(self.set_labels[self.set_row].clone());
        let saved = self.sets.as_ref().unwrap().name(self.set_row).is_some();
        self.setup_page(if saved { 2 } else { 1 }, 0);
        self.draw();
        help(
            63,
            self.chinese,
            (
                c"应用或保存猎人的武器和防具幻化。",
                c"Apply or save the hunter's weapon and armor appearances.",
            ),
        );
    }

    fn appearances(&mut self, h: Hunter, target: Target) {
        self.screen = Screen::Appearances(target);
        self.filter(h, target, String::new());
    }

    fn filter(&mut self, h: Hunter, target: Target, query: String) {
        self.skip_preview = None;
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
        self.models = catalog::menu_appearances(target.category(), h.gender, normalized);
        if self.models.is_empty() {
            play_sound(3);
        }
        self.query = if normalized.is_empty() {
            String::new()
        } else {
            query
        };
        let current = target.selected();
        let focus = self
            .models
            .iter()
            .position(|entry| entry.matches_selection(current))
            .map_or_else(
                || {
                    if self.query.is_empty() || self.models.is_empty() {
                        usize::from(current == EMPTY_LOOK)
                    } else {
                        target.first_catalog_row()
                    }
                },
                |index| index + target.first_catalog_row(),
            );
        self.setup_page(self.models.len() + target.first_catalog_row(), focus);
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
            (true, false, _) if self.models.is_empty() => "没有匹配的外观　X 重搜　Y 清除　ZL 还原",
            (false, false, _) if self.models.is_empty() => "No matching looks   X Search   Y Clear",
            (true, true, true) => "X 搜索　ZL 还原　左右翻页　光标预览",
            (true, true, false) => "X 搜索　ZL 还原　确认后随从出场时显示",
            (true, false, _) => "X 重新搜索　Y 清除筛选　ZL 还原",
            (false, true, true) => "X Search   ZL Restore   Left/Right Page",
            (false, true, false) => "X Search   ZL Restore   Apply for next deployment",
            (false, false, _) => "X Search   Y Clear filter   ZL Restore",
        };
        if let Ok(status) = CString::new(status) {
            self.status = Some(status);
            self.status_index ^= 1;
            help_text(self.status_index, self.status.as_deref().unwrap());
        }
    }

    fn confirm(&mut self, action: Action) {
        let prompt = match action {
            Action::Look {
                selection: STOCK, ..
            } => {
                clear_previews();
                (
                    c"还原该部位的装备外观？",
                    c"Restore this equipment slot's look?",
                )
            }
            Action::Look {
                selection: EMPTY_LOOK,
                ..
            } => (c"应用无装备外观？", c"Apply the unequipped look?"),
            Action::Look { .. } => (c"应用所选外观？", c"Apply the selected appearance?"),
            Action::HideWeapon(_, Visibility::Shown) => {
                (c"始终显示武器？", c"Always show the weapon?")
            }
            Action::HideWeapon(_, Visibility::AlwaysHidden) => {
                (c"一直隐藏武器？", c"Always hide the weapon?")
            }
            Action::HideWeapon(_, Visibility::HiddenWhileSheathed) => (
                c"仅在武器收起时隐藏？",
                c"Hide the weapon only while sheathed?",
            ),
            Action::Set => (c"应用幻化组合？", c"Apply this appearance set?"),
        };
        self.screen = Screen::Confirm(action);
        self.heading = Some(localized(self.chinese, prompt).to_owned());
        self.setup_page(ANSWERS.len(), 1);
        self.draw();
        play_sound(1);
        help(66, self.chinese, prompt);
    }

    fn weapon_hide_modes(&mut self, target: Target) {
        let title = (c"武器隐藏方式", c"Weapon Visibility");
        clear_previews();
        self.screen = Screen::WeaponHide(target);
        self.heading = Some(localized(self.chinese, title).to_owned());
        self.setup_page(
            WEAPON_HIDE_MODES.len(),
            visibility(target.category()) as usize,
        );
        self.draw();
        help(66, self.chinese, title);
    }

    fn return_to_looks(&mut self, target: Target, row: usize, skip_preview: bool) {
        self.screen = Screen::Appearances(target);
        self.skip_preview = skip_preview.then_some(row);
        self.setup_page(self.models.len() + target.first_catalog_row(), row);
        self.draw();
        self.appearance_help(target);
    }

    fn finish_confirmation(&mut self, action: Action, yes: bool) {
        clear_previews();
        let success = match action {
            Action::Look {
                target,
                selection,
                row,
            } => {
                let applied = yes && target.choose(selection);
                let row = if applied && selection == STOCK {
                    0
                } else {
                    row
                };
                self.return_to_looks(target, row, !applied);
                applied
            }
            Action::HideWeapon(target, mode) => {
                let applied = yes && storage::choose_visibility(target.category(), mode);
                self.return_to_looks(target, 1, false);
                applied
            }
            Action::Set => {
                let applied = yes && self.sets.as_ref().unwrap().apply(self.set_row);
                if applied {
                    self.show_sets();
                } else {
                    self.show_set_actions();
                }
                applied
            }
        };
        if !yes {
            play_sound(2);
        } else if success {
            play_sound(1);
            help(
                65,
                self.chinese,
                match action {
                    Action::Look {
                        selection: STOCK, ..
                    } => (c"已还原装备外观。", c"Equipment look restored."),
                    Action::Look { .. } => (c"外观已应用。", c"Appearance applied."),
                    Action::HideWeapon(..) => {
                        (c"已保存武器显示设置。", c"Weapon visibility saved.")
                    }
                    Action::Set => (c"已应用幻化组合。", c"Appearance set applied."),
                },
            );
        } else {
            self.set_save_error();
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
            Screen::Parts if dye::enabled() && index == self.appearance_part_count() => {
                Some(localized(self.chinese, DYE_LABEL))
            }
            Screen::Parts if self.fusion_row() == Some(index) => {
                Some(localized(self.chinese, FUSION_LABEL))
            }
            Screen::Parts => PARTS[..self.appearance_part_count()]
                .get(index)
                .map(|&pair| localized(self.chinese, pair)),
            Screen::Dye => None,
            Screen::Cats => self.cats.get(index).map(|cat| cat.name.as_c_str()),
            Screen::CatParts => PARTS[..palico::PART_COUNT]
                .get(index)
                .map(|&pair| localized(self.chinese, pair)),
            Screen::Sets => self.set_labels.get(index).map(CString::as_c_str),
            Screen::SetActions => {
                let saved = self.sets.as_ref()?.name(self.set_row).is_some();
                match (saved, index) {
                    (true, 0) => Some(localized(self.chinese, APPLY_SET)),
                    (true, 1) | (false, 0) => Some(localized(self.chinese, SAVE_SET)),
                    _ => None,
                }
            }
            Screen::Confirm(_) => ANSWERS
                .get(index)
                .map(|&pair| localized(self.chinese, pair)),
            Screen::WeaponHide(_) => WEAPON_HIDE_MODES
                .get(index)
                .map(|&pair| localized(self.chinese, pair)),
            Screen::Appearances(_) if index == 0 => Some(localized(
                self.chinese,
                (c"还原装备外观", c"Restore Equipment Look"),
            )),
            Screen::Appearances(target) if index == 1 && target.has_weapon_hide_row() => {
                Some(localized(self.chinese, (c"隐藏武器", c"Hide Weapon")))
            }
            Screen::Appearances(target) if index == 1 && target.first_catalog_row() == 2 => {
                Some(localized(self.chinese, (c"无装备外观", c"Unequipped Look")))
            }
            Screen::Appearances(target) => self
                .models
                .get(index - target.first_catalog_row())
                .map(|entry| localized(self.chinese, entry.labels)),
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
        if self.screen == Screen::Dye && self.layout == Layout::Smithy {
            dye::close_carrier(self.owner, 0);
        }
        self.owner = 0;
        self.keyboard = 0;
        self.sets = None;
        preview_camera::close();
        clear_previews();
    }

    fn tick(&mut self, h: Hunter, pressed: u32, mut repeat: u32) {
        let ui = self.owner;
        let rotating = self.keyboard == 0 && preview_camera::rotate(h.address);
        if rotating {
            // The right stick also emits legacy directional input on Recomp.
            repeat &= !0xa0;
        }
        if self.screen == Screen::Dye {
            let active = match self.layout {
                Layout::ItemBox => dye::update(ui, rotating),
                Layout::Smithy => dye::update_carrier(rotating),
            };
            if !active {
                if self.layout == Layout::Smithy {
                    dye::close_carrier(ui, self.dye_parent_panels);
                }
                self.parts();
            }
            return;
        }
        if self.screen == Screen::SetActions && self.keyboard != 0 {
            if let Some(result) = keyboard::result(self.keyboard) {
                self.keyboard = 0;
                if let Some(name) = result {
                    let name = if name.is_empty() {
                        format!(
                            "{} {:02}",
                            if self.chinese { "组合" } else { "Set" },
                            self.set_row + 1
                        )
                    } else {
                        name
                    };
                    if self.sets.as_mut().unwrap().save(self.set_row, &name) {
                        self.show_sets();
                        play_sound(1);
                        help(
                            65,
                            self.chinese,
                            (c"已保存幻化组合。", c"Appearance set saved."),
                        );
                    } else {
                        self.set_save_error();
                    }
                } else {
                    self.show_set_actions();
                }
            }
            return;
        }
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
            if pressed & RESTORE_LOOK != 0 {
                let row = selector_index(ui + self.layout.selector());
                self.confirm(Action::Look {
                    target,
                    selection: STOCK,
                    row,
                });
                return;
            }
        }
        if pressed & CANCEL != 0 {
            play_sound(2);
            match self.screen {
                Screen::Parts => self.restore(),
                Screen::Dye => unreachable!(),
                Screen::Cats => self.parts(),
                Screen::CatParts => self.cats(),
                Screen::Sets => self.parts(),
                Screen::SetActions => self.show_sets(),
                Screen::Confirm(action) => self.finish_confirmation(action, false),
                Screen::WeaponHide(target) => self.return_to_looks(target, 1, false),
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
            self.skip_preview = None;
            if self.screen == Screen::Parts {
                self.parts_heading();
            }
            self.draw();
            if let Screen::Appearances(target) = self.screen {
                self.appearance_help(target);
            }
        }
        let row = selector_index(selector);
        match self.screen {
            Screen::Confirm(action) if pressed & CONFIRM != 0 => {
                self.finish_confirmation(action, row == 0);
            }
            Screen::WeaponHide(target)
                if pressed & CONFIRM != 0 && row < WEAPON_HIDE_MODES.len() =>
            {
                self.confirm(Action::HideWeapon(target, Visibility::ALL[row]));
            }
            Screen::Parts if pressed & CONFIRM != 0 && row == SETS_ROW => {
                if let Some(library) = sets::Library::load() {
                    self.part_row = row as u8;
                    self.sets = Some(library);
                    play_sound(1);
                    self.show_sets();
                } else {
                    self.set_save_error();
                }
            }
            Screen::Sets if pressed & CONFIRM != 0 && row < sets::COUNT => {
                self.set_row = row;
                play_sound(1);
                self.show_set_actions();
            }
            Screen::SetActions if pressed & CONFIRM != 0 => {
                let library = self.sets.as_ref().unwrap();
                if row == 0 && library.name(self.set_row).is_some() {
                    self.confirm(Action::Set);
                } else if let Some(manager) =
                    keyboard::open(library.name(self.set_row).unwrap_or(c""))
                {
                    self.keyboard = manager;
                    help(
                        75,
                        self.chinese,
                        (
                            c"输入组合名称并确认保存。",
                            c"Name the set and confirm to save.",
                        ),
                    );
                }
            }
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
                palico::load_for(h.slot);
                self.part_row = row as u8;
                self.cat_row = self.cat_row.min(self.cats.len() - 1);
                play_sound(1);
                self.cats();
            }
            Screen::Parts if pressed & CONFIRM != 0 && self.fusion_row() == Some(row) => {
                let chinese = self.chinese;
                self.restore();
                if native_fusion::open(ui, chinese) {
                    play_sound(1);
                } else {
                    self.open(ui, h, Layout::Smithy, chinese);
                    self.set_save_error();
                }
            }
            Screen::Parts
                if pressed & CONFIRM != 0
                    && dye::enabled()
                    && row == self.appearance_part_count() =>
            {
                self.part_row = row as u8;
                match self.layout {
                    Layout::ItemBox => dye::open(ui),
                    Layout::Smithy => {
                        let Some(panels) = dye::open_for_smithy(ui) else {
                            play_sound(3);
                            return;
                        };
                        self.dye_parent_panels = panels;
                    }
                }
                self.screen = Screen::Dye;
                play_sound(1);
            }
            Screen::Parts if pressed & CONFIRM != 0 && row < self.part_count() => {
                let category = if row == KINSECT_ROW {
                    crate::KINSECT
                } else if row == 0 {
                    usize::from(h.weapon)
                } else {
                    14 + row
                };
                if row == 0
                    && (category >= WEAPON_COUNT
                        || category == crate::KINSECT
                        || catalog::MODELS[category].is_empty())
                {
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
                if row == 1 && target.has_weapon_hide_row() {
                    if pressed & CONFIRM != 0 {
                        self.weapon_hide_modes(target);
                    } else {
                        clear_previews();
                    }
                    return;
                }
                let model = match row {
                    0 => STOCK,
                    1 if target.first_catalog_row() == 2 => EMPTY_LOOK,
                    _ => {
                        let Some(entry) = self.models.get(row - target.first_catalog_row()) else {
                            return;
                        };
                        entry.selection
                    }
                };
                if pressed & CONFIRM != 0 {
                    target.preview(h, model);
                    self.confirm(Action::Look {
                        target,
                        selection: model,
                        row,
                    });
                } else if self.skip_preview != Some(row)
                    && (model != target.selected()
                        || (target.is_hunter_weapon() && row >= target.first_catalog_row()))
                {
                    target.preview(h, model);
                } else {
                    clear_previews();
                }
            }
            _ => {}
        }
    }

    fn set_save_error(&self) {
        play_sound(3);
        help(
            67,
            self.chinese,
            (
                c"无法读取或保存幻化。",
                c"Could not read or save the appearance.",
            ),
        );
    }
}

pub(crate) fn open_box(ui: u32, h: Hunter, chinese: bool) {
    storage::load_current();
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

pub(crate) fn box_dye_active(ui: u32) -> bool {
    let menu = unsafe { &*core::ptr::addr_of!(MENU) };
    menu.owner == ui && menu.layout == Layout::ItemBox && menu.screen == Screen::Dye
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
    if native_fusion::owns_parent(ui) {
        return 0;
    }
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
                storage::load_current();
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
    native_fusion::close_for(ui);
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
    if let Some(replacement) = native_fusion::dialog_text(category, group, index) {
        return replacement;
    }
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
