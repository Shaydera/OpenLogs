mod support;

use std::collections::BTreeMap;

use openlogs_gamedata::{Movement, RaidMapError, creature_model, skeleton_file};
use support::{CUT_OUT, array, model_data, model_file, put, shorts, skin, split_model};

const STAND: u16 = 0;
const IN_THIS_FILE: u32 = 0x20;
const TURN: [f32; 4] = [0.0, 0.0, 0.6, 0.8];
/// The own body and the first variation.
const BODY: u32 = 0;
const VARIATION: u32 = 11;
const HEAD: u32 = 11;

fn append(data: &mut Vec<u8>, bytes: &[u8]) -> usize {
    let at = data.len();
    data.extend(bytes);
    at
}

fn packed(turn: [f32; 4]) -> Vec<u8> {
    shorts(&turn.map(|part| ((part * 32767.0) as i32 - 32768) as u16))
}

/// The triangle hangs on one bone that turns within a second, either in its
/// standing movement or, with a clock of `loop_ms`, all the time.
fn creature(movement: u16, flags: u32, loop_ms: Option<u32>) -> Vec<u8> {
    model_file(&creature_data(movement, flags, loop_ms))
}

fn creature_data(movement: u16, flags: u32, loop_ms: Option<u32>) -> Vec<u8> {
    let mut data = model_data(CUT_OUT, 1.0);
    let vertices_at = u32::from_le_bytes(data[64..68].try_into().unwrap()) as usize;
    for vertex in 0..3 {
        put(&mut data, vertices_at + vertex * 48 + 12, &[200, 55, 0, 0]);
    }

    let mut sequence = [0; 64];
    put(&mut sequence, 0, &movement.to_le_bytes());
    put(&mut sequence, 4, &2000u32.to_le_bytes());
    put(&mut sequence, 8, &2.5f32.to_le_bytes());
    put(&mut sequence, 12, &flags.to_le_bytes());
    let sequences_at = append(&mut data, &sequence);
    put(&mut data, 28, &array(1, sequences_at));

    if let Some(length) = loop_ms {
        let clocks_at = append(&mut data, &length.to_le_bytes());
        put(&mut data, 20, &array(1, clocks_at));
    }

    let times = [0u32, 1000].map(u32::to_le_bytes).concat();
    let times_at = append(&mut data, &times);
    let turns = [packed([0.0, 0.0, 0.0, 1.0]), packed(TURN)].concat();
    let turns_at = append(&mut data, &turns);
    let times_of_movement_at = append(&mut data, &array(2, times_at));
    let turns_of_movement_at = append(&mut data, &array(2, turns_at));

    let mut bone = [0; 88];
    put(&mut bone, 8, &(-1i16).to_le_bytes());
    for track_at in [16, 36, 56] {
        put(&mut bone, track_at + 2, &(-1i16).to_le_bytes());
    }
    let clock = if loop_ms.is_some() { 0i16 } else { -1 };
    put(&mut bone, 38, &clock.to_le_bytes());
    put(&mut bone, 40, &array(1, times_of_movement_at));
    put(&mut bone, 48, &array(1, turns_of_movement_at));
    put(
        &mut bone,
        76,
        &[1.0f32, 2.0, 3.0].map(f32::to_le_bytes).concat(),
    );
    let bones_at = append(&mut data, &bone);
    put(&mut data, 44, &array(1, bones_at));

    let kinds: Vec<u8> = [BODY, VARIATION]
        .iter()
        .flat_map(|kind| [*kind, 0, 0, 0])
        .flat_map(u32::to_le_bytes)
        .collect();
    let kinds_at = append(&mut data, &kinds);
    put(&mut data, 80, &array(2, kinds_at));

    let mut head = [0; 40];
    put(&mut head, 0, &HEAD.to_le_bytes());
    put(&mut head, 16, &4.0f32.to_le_bytes());
    let head_at = append(&mut data, &head);
    put(&mut data, 240, &array(1, head_at));
    data
}

#[test]
fn a_movement_turns_the_bones_its_corners_hang_on() {
    let model = creature_model(&creature(STAND, IN_THIS_FILE, None), None).unwrap();

    let clip = &model.clips().unwrap()[0];
    let parts = model
        .parts(&skin(1, 1), &BTreeMap::from([(VARIATION, 77)]), |_| true)
        .unwrap();

    assert_eq!(model.bones()[0].parent, None);
    assert_eq!(model.bones()[0].pivot, [1.0, 2.0, 3.0]);
    assert_eq!(
        (clip.movement, clip.length_ms, clip.yards_per_second),
        (Movement::Stand, 2000, 2.5)
    );
    let turns = &clip.bones[0].turns;
    assert_eq!((clip.bones[0].bone, &turns.times), (0, &vec![0, 1000]));
    for (read, meant) in turns.values[1].iter().zip(TURN) {
        assert!((read - meant).abs() < 0.001, "{:?}", turns.values[1]);
    }
    assert_eq!(parts[0].part.texture, 77);
    assert_eq!(parts[0].weights[2], [200, 55, 0, 0]);
    assert_eq!(parts[0].bones[2], [0, 0, 0, 0]);
}

#[test]
fn what_moves_all_the_time_has_its_own_clock() {
    let model = creature_model(&creature(STAND, IN_THIS_FILE, Some(1500)), None).unwrap();

    let loops = model.loops().unwrap();

    assert!(model.clips().unwrap()[0].bones.is_empty());
    assert_eq!(loops[0].length_ms, 1500);
    assert_eq!(loops[0].bones[0].turns.times, [0, 1000]);
}

#[test]
fn only_the_chosen_parts_show() {
    let model = creature_model(&creature(STAND, IN_THIS_FILE, None), None).unwrap();
    let textures = BTreeMap::from([(VARIATION, 77)]);

    let parts = model.parts(&skin(1, 1), &textures, |number| number != 0);

    assert!(parts.unwrap().is_empty());
}

#[test]
fn a_movement_kept_in_another_file_is_an_error() {
    let model = creature_model(&creature(STAND, 0, None), None).unwrap();

    assert!(matches!(
        model.clips(),
        Err(RaidMapError::MovementElsewhere(Movement::Stand))
    ));
}

#[test]
fn bones_in_a_file_of_their_own_move_the_same() {
    for loop_ms in [None, Some(1500)] {
        let data = creature_data(STAND, IN_THIS_FILE, loop_ms);
        let whole = creature_model(&model_file(&data), None).unwrap();
        let [model, bones] = split_model(&data, 700);

        let split = creature_model(&model, Some(bones)).unwrap();

        assert_eq!(skeleton_file(&model).unwrap(), Some(700));
        assert_eq!(split.bones(), whole.bones());
        assert_eq!(split.clips().unwrap(), whole.clips().unwrap());
        assert_eq!(split.loops().unwrap(), whole.loops().unwrap());
        assert_eq!(split.attachment(HEAD).unwrap().place, [0.0, 0.0, 4.0]);
    }
}

#[test]
fn a_model_without_its_bones_is_an_error() {
    let [model, _] = split_model(&creature_data(STAND, IN_THIS_FILE, None), 700);

    assert!(matches!(
        creature_model(&model, None),
        Err(RaidMapError::BonesElsewhere)
    ));
}
