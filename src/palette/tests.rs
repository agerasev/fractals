use super::*;

fn red_to_blue() -> Palette {
    let mut palette = Palette {
        repeat: false,
        ..Default::default()
    };
    palette.set_count(2);
    palette.edit(0, 10.0, [255, 0, 0]);
    palette.edit(1, 30.0, [0, 0, 255]);
    palette
}

#[test]
fn absolute_steps_interpolate_and_clamp() {
    let palette = red_to_blue();
    assert_eq!(palette.sample(-10.0), [1.0, 0.0, 0.0]);
    assert_eq!(palette.sample(10.0), [1.0, 0.0, 0.0]);
    assert_eq!(palette.sample(20.0), [0.5, 0.0, 0.5]);
    assert_eq!(palette.sample(30.0), [0.0, 0.0, 1.0]);
    assert_eq!(palette.sample(1e6), [0.0, 0.0, 1.0]);
}

#[test]
fn repeat_uses_first_to_last_interval_and_handles_equal_positions() {
    let mut palette = red_to_blue();
    palette.repeat = true;
    assert_eq!(palette.sample(40.0), palette.sample(20.0));
    assert_eq!(palette.sample(0.0), palette.sample(20.0));
    assert_eq!(palette.sample(30.0), palette.sample(10.0));
    palette.edit(1, 10.0, [0, 0, 255]);
    assert_eq!(palette.sample(9.0), [1.0, 0.0, 0.0]);
    assert_eq!(palette.sample(10.0), [0.0, 0.0, 1.0]);
    assert_eq!(palette.sample(20.0), [0.0, 0.0, 1.0]);
}

#[test]
fn count_edits_preserve_endpoints_ids_and_order() {
    let mut palette = red_to_blue();
    let endpoints = [palette.stops()[0], palette.stops()[1]];
    palette.set_count(1000);
    assert_eq!(palette.stops().len(), MAX_STOPS);
    assert_eq!(palette.stops()[0], endpoints[0]);
    assert_eq!(palette.stops()[MAX_STOPS - 1], endpoints[1]);
    let ids: std::collections::BTreeSet<_> = palette.stops().iter().map(|s| s.id).collect();
    assert_eq!(ids.len(), MAX_STOPS);
    assert!(
        palette
            .stops()
            .windows(2)
            .all(|s| s[0].position <= s[1].position)
    );
    let before = palette.stops()[1];
    palette.edit(1, f32::NAN, before.color);
    assert_eq!(palette.stops()[1], before);
    palette.edit(1, -100.0, before.color);
    assert_eq!(palette.stops()[1].position, palette.stops()[0].position);
    palette.edit(1, 1e9, before.color);
    assert_eq!(palette.stops()[1].position, palette.stops()[2].position);
    palette.set_count(0);
    palette.remove(0);
    assert_eq!(palette.stops(), endpoints);
}
