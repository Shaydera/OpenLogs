mod support;

use openlogs_gamedata::{Look, prop_model};
use support::{BLEND, CUT_OUT, model, skin};

#[test]
fn a_prop_lists_its_parts_with_their_textures() {
    let model = prop_model(&model(CUT_OUT, 1.0)).unwrap();

    let parts = model.parts(&skin(1, 1)).unwrap();

    assert_eq!(model.skin, 900);
    let part = &parts[0];
    assert_eq!(
        (part.texture, part.look, part.two_sided),
        (42, Look::CutOut, true)
    );
    assert_eq!(part.places[1], [1.0, 0.0, 2.0]);
    assert_eq!(part.normals[1], [0.0, 0.0, 1.0]);
    assert_eq!(part.uvs[1], [1.0, 0.0]);
    assert_eq!(part.triangles, [[0, 1, 2]]);
}

#[test]
fn a_part_drawn_twice_is_listed_once() {
    let model = prop_model(&model(CUT_OUT, 1.0)).unwrap();

    assert_eq!(model.parts(&skin(2, 1)).unwrap().len(), 1);
}

#[test]
fn a_faint_part_says_how_strongly_it_shows() {
    let faint = prop_model(&model(BLEND, 0.25)).unwrap();
    let hidden = prop_model(&model(BLEND, 0.0)).unwrap();

    let strength = faint.parts(&skin(1, 1)).unwrap()[0].strength;

    assert!((strength - 0.25).abs() < 0.001, "{strength}");
    assert!(hidden.parts(&skin(1, 1)).unwrap().is_empty());
}

#[test]
fn an_effect_shaped_by_a_second_texture_is_left_out() {
    let effect = prop_model(&model(BLEND, 1.0)).unwrap();
    let bark = prop_model(&model(CUT_OUT, 1.0)).unwrap();

    assert!(effect.parts(&skin(1, 2)).unwrap().is_empty());
    assert_eq!(bark.parts(&skin(1, 2)).unwrap().len(), 1);
}
