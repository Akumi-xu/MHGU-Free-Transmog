use core::ffi::CStr;
use core::sync::atomic::{AtomicU8, Ordering::Relaxed};

const STOCK_MODEL: usize = usize::MAX;

pub(crate) struct Appearance {
    pub model: u16,
    genders: u8,
    pub order: u16,
    pub zh: &'static CStr,
    pub en: &'static CStr,
    search: &'static str,
    available: (u8, usize),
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
        }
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

    pub fn matches(&self, query: &str) -> bool {
        query.is_empty()
            || self
                .search
                .as_bytes()
                .windows(query.len())
                .any(|part| part.eq_ignore_ascii_case(query.as_bytes()))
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

pub(crate) fn supports_model(category: usize, model: u16, gender: Option<u8>) -> bool {
    let group = MODELS[category];
    let first = group.partition_point(|entry| entry.model < model);
    group[first..]
        .iter()
        .take_while(|entry| entry.model == model)
        .any(|entry| gender.is_none_or(|gender| entry.visible_to(gender)))
}
