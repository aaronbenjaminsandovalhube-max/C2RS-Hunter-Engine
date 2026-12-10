use super::*;
use crate::area::{Area, MIN_TERRAIN_LIGHT};
use alloc::{vec, vec::Vec};
use c2_formats::map::{LANDING, NO_OBJECT};

const BASE: u8 = 200;
const AT: (i32, i32) = (100, 100);

fn object(
    line_length: i32,
    line_intensity: i32,
    circle_radius: i32,
    circle_intensity: i32,
) -> Object {
    Object {
        info: ObjectInfo {
            radius: 0,
            y_lo: 0,
            y_hi: 0,
            line_length,
            line_intensity,
            circle_radius,
            circle_intensity,
            flags: 0,
            grass_radius: 0,
            default_light: 0,
            last_ani_time: 0,
            bound_r: 0.0,
            reserved: [0; 16],
        },
        model: Default::default(),
        sprite: vec![],
        animation: None,
    }
}

/// The darkened vertices, as offsets from `AT` with how much each lost.
fn darkened(light: &[u8]) -> Vec<(i32, i32, i32)> {
    let mut out = Vec::new();
    for (i, &l) in light.iter().enumerate() {
        if l != BASE {
            let (x, y) = ((i % MAP_SIZE) as i32, (i / MAP_SIZE) as i32);
            out.push((x - AT.0, y - AT.1, i32::from(BASE) - i32::from(l)));
        }
    }
    out.sort_unstable();
    out
}

fn shadow_of(o: &Object, time: TimeOfDay) -> Vec<(i32, i32, i32)> {
    let mut light = vec![BASE; CELLS];
    object_shadow(&mut light, AT, &o.info, time);
    darkened(&light)
}

#[test]
fn a_circle_fades_linearly_to_its_rim() {
    let mut light = vec![BASE; CELLS];
    shadow_circle(&mut light, AT.0 * 256, AT.1 * 256, 512, 64);
    // Centre 64; 256 away 32; diagonal (r = 362) 64 * 150 / 512 = 18; the
    // vertices exactly on the rim lose nothing.
    let mut want = vec![(0, 0, 64)];
    for (x, y) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        want.push((x, y, 32));
    }
    for (x, y) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
        want.push((x, y, 18));
    }
    want.sort_unstable();
    assert_eq!(darkened(&light), want);
}

#[test]
fn shadows_stop_at_32_and_stay_on_the_map() {
    let mut light = vec![40; CELLS];
    add_shadow(&mut light, 5, 5, 100);
    assert_eq!(light[idx(5, 5)], 32);
    add_shadow(&mut light, 5, 5, 100);
    assert_eq!(light[idx(5, 5)], 32);
    // As the original: ground darker than the floor comes up to it.
    light[idx(6, 5)] = 10;
    add_shadow(&mut light, 6, 5, 0);
    assert_eq!(light[idx(6, 5)], 32);
    let before = light.clone();
    for (x, y) in [(-1, 0), (0, -1), (1024, 0), (0, 1024)] {
        add_shadow(&mut light, x, y, 8);
    }
    shadow_circle(&mut light, -5000, -5000, 512, 64);
    assert_eq!(light, before);
}

#[test]
fn the_line_falls_by_time_of_day() {
    // A trunk: a line of length 512, no crown.
    let o = object(512, 24, 0, 16);
    // The foot patch: the cell's four corners, 181 away: 48 * 75 / 256 = 14.
    let foot = [(0, 0, 14), (1, 0, 14), (0, 1, 14), (1, 1, 14)];
    let want = |cells: &[i32]| {
        let mut v: Vec<(i32, i32, i32)> = foot.to_vec();
        for &i in cells {
            match v.iter_mut().find(|p| (p.0, p.1) == (i, i)) {
                Some(p) => p.2 += 24,
                None => v.push((i, i, 24)),
            }
        }
        v.sort_unstable();
        v
    };
    // Day: 512 / 128 = 4, so three steps. Dawn and night: 512 / 70 = 7.
    assert_eq!(shadow_of(&o, TimeOfDay::Day), want(&[1, 2, 3]));
    assert_eq!(shadow_of(&o, TimeOfDay::Dusk), want(&[1, 2, 3, 4, 5, 6]));
    assert_eq!(
        shadow_of(&o, TimeOfDay::Night),
        want(&[-1, -2, -3, -4, -5, -6])
    );
}

#[test]
fn the_crown_lies_two_lengths_along_the_line() {
    // No line intensity, so only the crown (radius 100 * 2, depth 8 * 4)
    // shows. Its centre is 1024 units out (4 cells), amid four vertices 181
    // away: 32 * 19 / 200 = 3.
    let o = object(512, 0, 100, 8);
    let at = |c: i32| vec![(c, c, 3), (c, c + 1, 3), (c + 1, c, 3), (c + 1, c + 1, 3)];
    assert_eq!(shadow_of(&o, TimeOfDay::Day), at(4));
    assert_eq!(shadow_of(&o, TimeOfDay::Dusk), at(4));
    assert_eq!(shadow_of(&o, TimeOfDay::Night), at(-4));
}

#[test]
fn the_length_is_rounded_down_to_whole_128s() {
    // 255 becomes 128: one cell by day (a foot patch, no line).
    assert_eq!(
        shadow_of(&object(255, 24, 0, 0), TimeOfDay::Day),
        shadow_of(&object(128, 24, 0, 0), TimeOfDay::Day)
    );
    // Under 128 there is no shadow at all without a crown.
    assert!(shadow_of(&object(127, 24, 0, 0), TimeOfDay::Dusk).is_empty());
}

#[test]
fn broken_values_are_harmless() {
    for v in [i32::MIN, -1, i32::MAX] {
        let o = object(v, v, v, v);
        shadow_of(&o, TimeOfDay::Day);
        shadow_of(&o, TimeOfDay::Night);
    }
}

fn area_with_object(cell: u16) -> Area {
    let flat = Area::flat(10);
    let (mut map, mut rsc) = (flat.map, flat.rsc);
    for l in &mut map.light {
        l.fill(BASE);
    }
    map.objects[idx(AT.0 as usize, AT.1 as usize)] = cell;
    rsc.objects = vec![object(512, 24, 0, 16)];
    Area::new(map, rsc, TimeOfDay::Day)
}

#[test]
fn loading_an_area_shades_each_light_map_exactly_once() {
    let mut area = area_with_object(0);
    let o = object(512, 24, 0, 16);
    for (t, time) in [TimeOfDay::Dusk, TimeOfDay::Day, TimeOfDay::Night]
        .into_iter()
        .enumerate()
    {
        assert_eq!(darkened(&area.map.light[t]), shadow_of(&o, time));
    }
    // Nothing later in a load or a hunt shades them again.
    let loaded = area.map.light.clone();
    area.set_trophy_mode();
    area.cycle = Some(crate::day_cycle::DayCycle::new(TimeOfDay::Day));
    area.cycle.as_mut().unwrap().advance(1_000_000);
    assert_eq!(area.map.light, loaded);
}

#[test]
fn empty_cells_and_landing_marks_cast_nothing() {
    for cell in [NO_OBJECT, LANDING, 7] {
        let area = area_with_object(cell);
        assert!(darkened(area.light_map()).is_empty(), "{cell}");
    }
}

#[test]
fn a_lean_load_shades_the_map_it_keeps() {
    let full = area_with_object(0);
    let flat = Area::flat(10);
    let mut map = flat.map;
    map.light = [Vec::new(), vec![BASE; CELLS], Vec::new()];
    map.objects[idx(AT.0 as usize, AT.1 as usize)] = 0;
    let mut rsc = flat.rsc;
    rsc.objects = vec![object(512, 24, 0, 16)];
    let lean = Area::new(map, rsc, TimeOfDay::Day);
    assert_eq!(lean.map.light[1], full.map.light[1]);
    assert!(lean.map.light[0].is_empty() && lean.map.light[2].is_empty());
}

#[test]
fn the_ground_is_never_drawn_darker_than_64() {
    let mut area = Area::flat(0);
    for l in &mut area.map.light {
        l.fill(32);
    }
    assert_eq!(area.light_at(0), 32.0);
    assert_eq!(
        area.ground_light(1000.0, 1000.0),
        f32::from(MIN_TERRAIN_LIGHT)
    );
}
