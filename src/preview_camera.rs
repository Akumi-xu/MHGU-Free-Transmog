use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use crate::{BASE, SESSION, byte, hunter, smithy::put32, word};

const CAMERA_UPDATE: u32 = 0x02_add4;
const CAMERA_MANAGER: u32 = 0x184_d750;
const INPUT_MANAGER: u32 = 0x188_c670;
const FACING: u32 = 4076;
const TARGET_FACING: u32 = 5280;
const ROTATE_LEFT: u32 = 0x80_0000;
const ROTATE_RIGHT: u32 = 0x20_0000;

static PLAYER: AtomicU32 = AtomicU32::new(0);
static ORIGINAL_FACING: AtomicU32 = AtomicU32::new(0);
static ORIGINAL_TARGET: AtomicU32 = AtomicU32::new(0);
static AZIMUTH: AtomicU32 = AtomicU32::new(0);
static BOX_PREVIEW: AtomicU32 = AtomicU32::new(0);

pub(crate) fn install(base: u32) {
    if word(base + CAMERA_UPDATE) == 0xe92d_4010 && word(base + CAMERA_UPDATE + 4) == 0xe1a0_4000 {
        forge::install_hook!(base, update);
    }
}

pub(crate) fn open(player: u32, at_box: bool) {
    close();
    ORIGINAL_FACING.store(word(player + FACING), Relaxed);
    ORIGINAL_TARGET.store(word(player + TARGET_FACING), Relaxed);
    AZIMUTH.store(u32::MAX, Relaxed);
    BOX_PREVIEW.store(u32::from(at_box), Relaxed);
    PLAYER.store(player, Relaxed);
}

pub(crate) fn close() {
    let player = PLAYER.swap(0, Relaxed);
    if player != 0 && hunter(Some(player)).is_some_and(|h| h.in_town) {
        put32(player + FACING, ORIGINAL_FACING.load(Relaxed));
        put32(player + TARGET_FACING, ORIGINAL_TARGET.load(Relaxed));
    }
}

pub(crate) fn rotate(player: u32) -> bool {
    let yaw = AZIMUTH.load(Relaxed);
    let input = word(BASE.load(Relaxed) + INPUT_MANAGER);
    if yaw > u32::from(u16::MAX) || input == 0 {
        return false;
    }
    let held = word(input + 27636);
    let turn = match held & (ROTATE_LEFT | ROTATE_RIGHT) {
        ROTATE_LEFT => -485,
        ROTATE_RIGHT => 485,
        _ => return false,
    };
    aim(player, yaw.wrapping_add_signed(turn) & 0xffff);
    true
}

fn aim(player: u32, yaw: u32) {
    AZIMUTH.store(yaw, Relaxed);
    put32(player + FACING, yaw);
    put32(player + TARGET_FACING, yaw);
}

fn float(address: u32) -> f32 {
    f32::from_bits(word(address))
}

fn horizontal_distance(x: f32, z: f32) -> f32 {
    x.abs().max(z.abs()) + 0.42 * x.abs().min(z.abs())
}

fn box_view(x: f32, z: f32) -> Option<(f32, f32, f32)> {
    if BOX_PREVIEW.load(Relaxed) == 0 {
        return None;
    }
    let session = word(BASE.load(Relaxed) + SESSION);
    if session == 0 {
        return None;
    }
    // These native camera angles can look through scenery or put the chest
    // between the hunter and the camera. Offsets are relative to the hunter.
    match (byte(session + 76), byte(session + 77)) {
        (4, 0) => Some((0.0, 168.0, 355.0)), // Yukumo outdoors
        (5, 0) => {
            // The Palico Ranch chest is accessible from several sides. Keep
            // the camera on the hunter's side of its interaction point.
            let dx = x - 913.0;
            let dz = z - 230.0;
            let distance = horizontal_distance(dx, dz);
            if distance > 8.0 {
                let reach = 285.0 / distance;
                Some((dx * reach, 150.0, dz * reach))
            } else {
                Some((0.0, 150.0, 285.0))
            }
        }
        (6, 1) => Some((117.0, 125.0, -117.0)), // Soaratorium room
        (7, 1) => Some((285.0, 150.0, 0.0)),    // Hunters' Pub preparation area
        _ => None,
    }
}

fn facing(x: f32, z: f32) -> u32 {
    // Approximate the angle in the game's 16-bit turn units.
    let ax = x.abs();
    let az = z.abs();
    let fraction = ax.min(az) / ax.max(az).max(1.0);
    let octant = fraction * (8192.0 + 2848.0 * (1.0 - fraction));
    let angle = if az >= ax { octant } else { 16384.0 - octant };
    let angle = if z >= 0.0 { angle } else { 32768.0 - angle };
    (if x >= 0.0 { angle } else { -angle } as i32 as u32) & 0xffff
}

#[forge::hook(offset = 0x02_add4)]
fn update(camera: u32) -> u32 {
    let result = original!(camera);
    let player = PLAYER.load(Relaxed);
    let manager = word(BASE.load(Relaxed) + CAMERA_MANAGER);
    if player == 0
        || manager == 0
        || word(manager + 84) != camera
        || !hunter(Some(player)).is_some_and(|h| h.in_town)
    {
        return result;
    }
    let x = float(player + 64);
    let y = float(player + 68);
    let z = float(player + 72);
    let offset = box_view(x, z);
    let (dx, dz) = offset.map_or_else(
        || (float(camera + 64) - x, float(camera + 72) - z),
        |(dx, _, dz)| (dx, dz),
    );
    let distance = horizontal_distance(dx, dz);
    if !(100.0..=900.0).contains(&distance) {
        return result;
    }
    if AZIMUTH.load(Relaxed) == u32::MAX {
        aim(player, facing(dx, dz));
    }
    let fov = (67.0 - distance * 0.06).clamp(32.0, 55.0);
    put32(camera + 60, fov.to_bits());
    if let Some((_, eye_height, _)) = offset {
        put32(camera + 64, (x + dx).to_bits());
        put32(camera + 68, (y + eye_height).to_bits());
        put32(camera + 72, (z + dz).to_bits());
        put32(camera + 80, 0);
        put32(camera + 84, 1.0_f32.to_bits());
        put32(camera + 88, 0);
    }
    put32(camera + 96, x.to_bits());
    put32(camera + 100, (y + 105.0).to_bits());
    put32(camera + 104, z.to_bits());
    result
}
