use alloc::vec::Vec;
use core::ffi::CStr;
use core::sync::atomic::{AtomicU8, Ordering::Relaxed};

const STOCK_MODEL: usize = usize::MAX;
const VARIANT: u16 = 1 << 15;

pub(crate) struct Appearance {
    pub model: u16,
    genders: u8,
    pub order: u16,
    pub zh: &'static CStr,
    pub en: &'static CStr,
    search: &'static str,
    available: (u8, usize),
    series: u16,
    palettes: [u8; 2],
}

impl Appearance {
    const fn new(
        model: u16,
        genders: u8,
        order: u16,
        zh: &'static CStr,
        en: &'static CStr,
        search: &'static str,
    ) -> Self {
        Self {
            model,
            genders,
            order,
            zh,
            en,
            search,
            available: (genders, STOCK_MODEL),
            series: 0,
            palettes: [0; 2],
        }
    }

    const fn variant(mut self, series: u16, palettes: [u8; 2]) -> Self {
        self.series = VARIANT | series;
        self.palettes(palettes)
    }

    const fn palettes(mut self, palettes: [u8; 2]) -> Self {
        self.palettes = palettes;
        self
    }

    pub fn selection(&self) -> u16 {
        if self.series == 0 {
            self.model
        } else {
            self.series
        }
    }

    pub fn matches_selection(&self, choice: u16) -> bool {
        self.selection() == choice || self.model == choice
    }

    const fn with_optional_model(
        model: u16,
        genders: u8,
        order: u16,
        zh: &'static CStr,
        en: &'static CStr,
        search: &'static str,
        available: (u8, usize),
    ) -> Self {
        Self {
            available,
            ..Self::new(model, genders, order, zh, en, search)
        }
    }

    pub fn visible_to(&self, gender: u8) -> bool {
        let (stock, optional) = self.available;
        let available = if optional == STOCK_MODEL {
            stock
        } else {
            stock | AVAILABLE[optional].load(Relaxed)
        };
        self.genders & available & (1 << gender) != 0
    }
}

struct ArmorSet {
    series: u16,
    pieces: [u16; 5],
    labels: (&'static CStr, &'static CStr),
    search: &'static str,
}

impl ArmorSet {
    fn available(&self, gender: u8) -> bool {
        self.pieces.iter().enumerate().all(|(part, &selection)| {
            selection == 0 || hunter_model(crate::WEAPON_COUNT + part, selection, gender).is_some()
        })
    }
}

include!("catalog_data.rs");

static AVAILABLE: [AtomicU8; OPTIONAL_MODELS.len()] =
    [const { AtomicU8::new(0) }; OPTIONAL_MODELS.len()];

pub(crate) fn load_optional_models() {
    let mount = forge::fs::romfs::mount_point();
    let mut found = 0;
    for (files, available) in OPTIONAL_MODELS.iter().zip(&AVAILABLE) {
        let mut genders = 0;
        for &(mask, path) in *files {
            if forge::fs::file_exists(&alloc::format!("{mount}:/{path}")) {
                genders |= mask;
                found += 1;
            }
        }
        available.store(genders, Relaxed);
    }
    log::info!("[free_transmog] found {} optional model archives", found);
}

#[derive(Clone, Copy)]
pub(crate) struct MenuAppearance {
    pub labels: (&'static CStr, &'static CStr),
    pub selection: u16,
    model: u16,
}

impl MenuAppearance {
    pub fn matches_selection(self, choice: u16) -> bool {
        self.selection == choice || (self.model != 0 && self.model == choice)
    }
}

fn text_matches(text: &str, query: &str) -> bool {
    query.is_empty()
        || text
            .as_bytes()
            .windows(query.len())
            .any(|part| part.eq_ignore_ascii_case(query.as_bytes()))
}

pub(crate) fn menu_appearances(category: usize, gender: u8, query: &str) -> Vec<MenuAppearance> {
    let mut stock: Vec<_> = MODELS[category]
        .iter()
        .enumerate()
        .filter(|(_, entry)| entry.visible_to(gender) && text_matches(entry.search, query))
        .collect();
    stock.sort_unstable_by_key(|&(index, entry)| (entry.order, index));
    stock
        .into_iter()
        .map(|(_, entry)| MenuAppearance {
            labels: (entry.zh, entry.en),
            selection: entry.selection(),
            model: entry.model,
        })
        .collect()
}

pub(crate) fn menu_armor_sets(gender: u8, query: &str) -> Vec<MenuAppearance> {
    ARMOR_SETS
        .iter()
        .filter(|set| text_matches(set.search, query) && set.available(gender))
        .map(|set| MenuAppearance {
            labels: set.labels,
            selection: set.series,
            model: 0,
        })
        .collect()
}

pub(crate) fn armor_parts(series: u16, gender: u8) -> [Option<u16>; 5] {
    if series == crate::STOCK {
        return [Some(crate::STOCK); 5];
    }
    ARMOR_SETS
        .iter()
        .find(|set| set.series == series && set.available(gender))
        .map_or([None; 5], |set| {
            set.pieces.map(|choice| (choice != 0).then_some(choice))
        })
}

fn entries_for_model(category: usize, model: u16) -> impl Iterator<Item = &'static Appearance> {
    let group = MODELS[category];
    let first = group.partition_point(|entry| entry.model < model);
    group[first..]
        .iter()
        .take_while(move |entry| entry.model == model)
}

fn appearance_for_selection(
    category: usize,
    choice: u16,
    gender: Option<u8>,
) -> Option<&'static Appearance> {
    if choice == 0 {
        return None;
    }
    let model = if choice & VARIANT != 0 {
        let lookups = if category < 15 {
            WEAPON_MODELS[category]
        } else if category < 20 {
            &ARMOR_MODELS
        } else {
            return None;
        };
        *lookups.get(usize::from(choice & !VARIANT))?
    } else {
        choice
    };
    entries_for_model(category, model).find(|entry| {
        entry.matches_selection(choice) && gender.is_none_or(|gender| entry.visible_to(gender))
    })
}

pub(crate) fn supports_selection(category: usize, choice: u16) -> bool {
    (choice == crate::EMPTY_LOOK && category >= crate::WEAPON_COUNT)
        || appearance_for_selection(category, choice, None).is_some()
}

pub(crate) fn hunter_model(category: usize, choice: u16, gender: u8) -> Option<u16> {
    appearance_for_selection(category, choice, Some(gender)).map(|entry| entry.model)
}

pub(crate) fn appearance_color(category: usize, choice: u16, gender: u8) -> Option<(u16, u8)> {
    let entry = appearance_for_selection(category, choice, Some(gender))?;
    Some((entry.model, entry.palettes[usize::from(gender)]))
}

pub(crate) fn armor_display(category: usize, choice: u16, gender: u8) -> Option<(u16, u16)> {
    let entry = appearance_for_selection(category, choice, Some(gender))?;
    Some((entry.model, entry.series & !VARIANT))
}
