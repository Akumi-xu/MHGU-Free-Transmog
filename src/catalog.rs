use core::ffi::CStr;

pub(crate) struct Appearance {
    pub model: u16,
    genders: u8,
    pub order: u16,
    pub zh: &'static CStr,
    pub en: &'static CStr,
    search: &'static str,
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
        }
    }

    pub fn visible_to(&self, gender: u8) -> bool {
        self.genders & (1 << gender) != 0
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

pub(crate) fn find(category: usize, model: u16) -> Option<&'static Appearance> {
    let group = MODELS[category];
    group
        .binary_search_by_key(&model, |entry| entry.model)
        .ok()
        .map(|index| &group[index])
}
