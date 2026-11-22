use core::ffi::CStr;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use forge::fs::{file_exists, savedata};
use forge::mt::fs::{MtFile, OpenMode};
use forge::mt::object::Object;
use log::info;

use crate::{CATEGORY_COUNT, STOCK, catalog, replace_choices, selected};

const PATHS: [&CStr; 2] = [c"savedata:/free_transmog.a", c"savedata:/free_transmog.b"];
const BODY_SIZE: usize = 8 + 2 * CATEGORY_COUNT;
const RECORD_SIZE: usize = BODY_SIZE + 4;
static LOADED: AtomicBool = AtomicBool::new(false);
static REVISION: AtomicU32 = AtomicU32::new(0);

pub(crate) struct Mount;

impl Mount {
    pub(crate) fn open() -> Option<Self> {
        savedata::mount().then(|| Self)
    }
}

impl Drop for Mount {
    fn drop(&mut self) {
        savedata::unmount();
    }
}

pub(crate) fn checksum(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811c_9dc5, |hash, &byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}

pub(crate) fn read_record(path: &CStr, data: &mut [u8]) -> Option<usize> {
    if !file_exists(path.to_str().ok()?) {
        return None;
    }
    let file = MtFile::open(path, OpenMode::Read).ok()?;
    let size = file.size();
    let complete = size <= data.len() && file.read(&mut data[..size]) == size;
    file.close();
    file.destroy();
    complete.then_some(size)
}

pub(crate) fn write_record(path: &CStr, data: &[u8]) -> bool {
    let Ok(file) = MtFile::open(path, OpenMode::Write) else {
        return false;
    };
    let written = file.write(data);
    file.close();
    file.destroy();
    written == data.len()
}

fn read(path: &CStr) -> Option<(u32, [u16; CATEGORY_COUNT])> {
    let mut data = [0; RECORD_SIZE];
    if read_record(path, &mut data)? != RECORD_SIZE
        || &data[..4] != b"TMG1"
        || checksum(&data[..BODY_SIZE]) != u32::from_le_bytes(data[BODY_SIZE..].try_into().ok()?)
    {
        return None;
    }
    let revision = u32::from_le_bytes(data[4..8].try_into().ok()?);
    let mut choices = [STOCK; CATEGORY_COUNT];
    for (index, field) in data[8..BODY_SIZE].chunks_exact(2).enumerate() {
        let model = u16::from_le_bytes([field[0], field[1]]);
        if catalog::supports_model(index, model, None) {
            choices[index] = model;
        }
    }
    Some((revision, choices))
}

pub(crate) fn load(refresh: bool) -> bool {
    if LOADED.load(Relaxed) {
        return true;
    }
    let Some(_mount) = Mount::open() else {
        return false;
    };
    let latest = PATHS
        .into_iter()
        .filter_map(read)
        .max_by_key(|(revision, _)| *revision);
    if let Some((revision, choices)) = latest {
        REVISION.store(revision, Relaxed);
        replace_choices(&choices, refresh);
        info!("[free_transmog] loaded appearance profile {}", revision);
    }
    LOADED.store(true, Relaxed);
    true
}

pub(crate) fn choose(category: usize, model: u16) -> bool {
    if !load(true) {
        return false;
    }
    if selected(category) == model {
        return true;
    }
    let Some(_mount) = Mount::open() else {
        return false;
    };
    let mut choices = core::array::from_fn(selected);
    choices[category] = model;
    let revision = REVISION.load(Relaxed) + 1;
    let mut data = [0; RECORD_SIZE];
    data[..4].copy_from_slice(b"TMG1");
    data[4..8].copy_from_slice(&revision.to_le_bytes());
    for (field, selection) in data[8..BODY_SIZE].chunks_exact_mut(2).zip(choices) {
        field.copy_from_slice(&selection.to_le_bytes());
    }
    let hash = checksum(&data[..BODY_SIZE]);
    data[BODY_SIZE..].copy_from_slice(&hash.to_le_bytes());
    let path = PATHS[(revision & 1) as usize];
    if !write_record(path, &data) || read(path) != Some((revision, choices)) {
        return false;
    }
    REVISION.store(revision, Relaxed);
    replace_choices(&choices, true);
    info!(
        "[free_transmog] saved category {} model {}",
        category, model
    );
    true
}
