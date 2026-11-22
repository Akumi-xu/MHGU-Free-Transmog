use alloc::{ffi::CString, format, vec, vec::Vec};
use core::ffi::CStr;
use forge::mt::fs::{MtFile, OpenMode};
use forge::mt::object::Object;
use forge::os::sync::OnceLock;
use log::{info, warn};

use super::{MODELS, MenuAppearance, entries_for_model, text_matches};
use crate::{CATEGORY_COUNT, WEAPON_COUNT, storage};

const SELECTION_BASE: u16 = 0x4000;
const MAX_MODEL: u16 = 999;
const MANIFEST_LIMIT: usize = 64 * 1024;
const ARMOR_PARTS: [&str; 5] = ["helm", "body", "arm", "wst", "leg"];
const CAT_PARTS: [&str; 3] = ["cat-weapon", "cat-head", "cat-body"];
const CAT_FILES: [&str; 3] = ["w", "h", "b"];
pub(crate) const MODEL: u32 = 0x58a15856;
pub(crate) const CLOTH: u32 = 0x535d969f;
pub(crate) const COLLISION: u32 = 0x0026e7ff;
pub(crate) const SETTINGS: u32 = 0x66c89ed2;

#[derive(Clone, Copy, Default)]
pub(crate) struct ArcResources {
    pub models: [u32; 2],
    pub cloth: u32,
    pub collision: u32,
    pub settings: u32,
}

struct Appearance {
    category: usize,
    model: u16,
    resources: [Option<ArcResources>; 2],
    zh: CString,
    en: CString,
}

static ENTRIES: OnceLock<Vec<Appearance>> = OnceLock::new();

pub(super) fn model_number(choice: u16) -> Option<u16> {
    (SELECTION_BASE + 1..=SELECTION_BASE + MAX_MODEL)
        .contains(&choice)
        .then(|| choice - SELECTION_BASE)
}

pub(crate) fn load() -> bool {
    let mount = forge::fs::romfs::mount_point();
    !ENTRIES
        .get_or_init(|| {
            let path = CString::new(format!("{mount}:/nativeNX/transmog/appearances.tsv")).unwrap();
            if !forge::fs::file_exists(path.to_str().unwrap()) {
                return Vec::new();
            }
            let mut raw = vec![0; MANIFEST_LIMIT];
            let Some(text) = storage::read_record(&path, &mut raw)
                .and_then(|size| core::str::from_utf8(&raw[..size]).ok())
            else {
                warn!("[free_transmog] unreadable custom appearance list (UTF-8, up to 64 KiB)");
                return Vec::new();
            };
            let mut entries: Vec<Appearance> = Vec::new();
            for (index, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                if let Some(entry) = parse(mount, line)
                    && !entries
                        .iter()
                        .any(|other| (other.category, other.model) == (entry.category, entry.model))
                {
                    entries.push(entry);
                } else {
                    warn!(
                        "[free_transmog] ignored custom appearance list row {}",
                        index + 1
                    );
                }
            }
            entries.sort_unstable_by_key(|entry| (entry.category, entry.model));
            info!(
                "[free_transmog] loaded {} custom appearances",
                entries.len()
            );
            entries
        })
        .is_empty()
}

fn category(slot: &str) -> Option<usize> {
    if let Some(code) = slot.strip_prefix('w')
        && code.len() == 2
        && let Ok(weapon) = code.parse::<usize>()
        && weapon < WEAPON_COUNT
        && weapon != crate::KINSECT
        && !MODELS[weapon].is_empty()
    {
        return Some(weapon);
    }
    if let Some(part) = ARMOR_PARTS.iter().position(|&part| part == slot) {
        return Some(WEAPON_COUNT + part);
    }
    CAT_PARTS
        .iter()
        .position(|&part| part == slot)
        .map(|part| CATEGORY_COUNT + part)
}

fn parse(mount: &str, line: &str) -> Option<Appearance> {
    let mut fields = line.split('\t').map(str::trim);
    let category = category(fields.next()?)?;
    let model: u16 = fields.next()?.parse().ok()?;
    let genders = match fields.next()? {
        "m" => 1,
        "f" => 2,
        "mf" => 3,
        _ => return None,
    };
    let name = fields.next()?;
    let en = fields.next().unwrap_or(name);
    if !(1..=MAX_MODEL).contains(&model)
        || entries_for_model(category, model).next().is_some()
        || name.is_empty()
        || en.is_empty()
        || fields.next().is_some()
    {
        return None;
    }
    let zh = CString::new(name).ok()?;
    let en = CString::new(en).ok()?;
    let resources = if category < WEAPON_COUNT {
        let arc = read_arc(
            format!("{mount}:/nativeNX/arc/weapon/w{category:02}/{model:03}.arc"),
            crate::has_second_part(category as u8),
        )?;
        core::array::from_fn(|gender| (genders & (1 << gender) != 0).then_some(arc))
    } else if category < CATEGORY_COUNT {
        let part = ARMOR_PARTS[category - WEAPON_COUNT];
        core::array::from_fn(|gender| {
            if genders & (1 << gender) == 0 {
                return None;
            }
            let sex = ['m', 'f'][gender];
            read_arc(
                format!("{mount}:/nativeNX/arc/player/com/{sex}/{model:03}/{part}.arc"),
                false,
            )
        })
    } else {
        let part = CAT_FILES[category - CATEGORY_COUNT];
        let arc = read_arc(
            format!("{mount}:/nativeNX/arc/otomo/mod/{model:03}/{part}.arc"),
            false,
        )?;
        [Some(arc); 2]
    };
    resources.iter().any(Option::is_some).then_some(Appearance {
        category,
        model,
        resources,
        zh,
        en,
    })
}

fn read_arc(path: alloc::string::String, two_models: bool) -> Option<ArcResources> {
    let path = CString::new(path).ok()?;
    let file = MtFile::open(&path, OpenMode::Read).ok()?;
    let resources = read_arc_table(file, two_models);
    file.close();
    file.destroy();
    resources
}

fn read_arc_table(file: &mut MtFile, two_models: bool) -> Option<ArcResources> {
    let mut header = [0; 12];
    if file.read(&mut header) != header.len() || &header[..6] != b"ARC\0\x11\0" {
        return None;
    }
    let count = usize::from(u16::from_le_bytes([header[6], header[7]]));
    let table_size = count * 80;
    let file_size = file.size();
    if file_size < header.len() + table_size {
        return None;
    }
    let mut table = vec![0; table_size];
    if file.read(&mut table) != table_size {
        return None;
    }
    let mut resources = ArcResources::default();
    let mut models = 0;
    for entry in table.chunks_exact(80) {
        let size = u32::from_le_bytes(entry[68..72].try_into().ok()?) as usize;
        let offset = u32::from_le_bytes(entry[76..80].try_into().ok()?) as usize;
        if offset < header.len() + table_size || offset.checked_add(size)? > file_size {
            return None;
        }
        let kind = u32::from_le_bytes(entry[64..68].try_into().ok()?);
        let ref_field = match kind {
            MODEL => {
                if models > usize::from(two_models) {
                    return None;
                }
                let field = &mut resources.models[models];
                models += 1;
                field
            }
            CLOTH => &mut resources.cloth,
            COLLISION => &mut resources.collision,
            SETTINGS => &mut resources.settings,
            _ => continue,
        };
        if *ref_field == 0 {
            let path = CStr::from_bytes_until_nul(&entry[..64]).ok()?.to_bytes();
            *ref_field = path_hash(path);
        }
    }
    (models != 0).then_some(resources)
}

fn path_hash(path: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in path {
        crc ^= u32::from(if byte == b'/' { b'\\' } else { byte });
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    crc
}

pub(super) fn available(category: usize, model: u16, gender: u8) -> bool {
    resources(category, model, gender).is_some()
}

pub(crate) fn resources(category: usize, model: u16, gender: u8) -> Option<ArcResources> {
    let entries = ENTRIES.get()?;
    let index = entries
        .binary_search_by_key(&(category, model), |entry| (entry.category, entry.model))
        .ok()?;
    entries[index].resources[usize::from(gender)]
}

pub(super) fn menu_appearances(
    category: usize,
    gender: u8,
    query: &str,
) -> impl Iterator<Item = MenuAppearance> + '_ {
    ENTRIES
        .get()
        .into_iter()
        .flatten()
        .filter_map(move |entry| {
            (entry.category == category
                && entry.resources[usize::from(gender)].is_some()
                && [&entry.zh, &entry.en]
                    .into_iter()
                    .any(|name| name.to_str().is_ok_and(|text| text_matches(text, query))))
            .then_some(MenuAppearance {
                labels: (&entry.zh, &entry.en),
                selection: SELECTION_BASE + entry.model,
                model: 0,
            })
        })
}
