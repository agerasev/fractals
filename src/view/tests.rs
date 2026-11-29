use super::*;

fn point(view: &View, position: Vec2, size: Vec2) -> Vec2 {
    let point = view
        .point_at(
            position.as_dvec2().to_array(),
            [size.x as u32, size.y as u32],
        )
        .unwrap();
    Vec2::new(point.re.to_f32().value(), point.im.to_f32().value())
}

fn input(events: Vec<Event>) -> CanvasInput {
    CanvasInput {
        events,
        ..Default::default()
    }
}

#[test]
fn zoom_preserves_cursor_anchor_at_high_dpi() {
    let mut navigation = Navigation::default();
    let size = Vec2::new(1600.0, 1200.0);
    let pointer = Vec2::new(230.0, 170.0);
    let before = point(&navigation.view, pointer * 2.0, size);
    navigation.update(
        &input(vec![
            Event::Moved(pointer),
            Event::Scroll(Vec2::new(0.0, 120.0)),
        ]),
        size,
        2.0,
    );
    assert!(navigation.view.vertical_span() < View::default().vertical_span());
    assert!(before.abs_diff_eq(point(&navigation.view, pointer * 2.0, size), 1e-6));
}

#[test]
fn drag_follows_pointer_and_cancellation_ends_capture() {
    let mut navigation = Navigation::default();
    let size = Vec2::new(1600.0, 1200.0);
    let start = Vec2::new(200.0, 150.0);
    let end = start + Vec2::new(40.0, 20.0);
    let anchor = point(&navigation.view, start * 2.0, size);
    navigation.update(
        &input(vec![
            Event::Button {
                button: Button::Primary,
                pressed: true,
                position: Some(start),
            },
            Event::Moved(end),
        ]),
        size,
        2.0,
    );
    assert!(anchor.abs_diff_eq(point(&navigation.view, end * 2.0, size), 1e-6));
    let view = navigation.view.clone();
    navigation.update(
        &input(vec![Event::Cancelled, Event::Moved(Vec2::ZERO)]),
        size,
        2.0,
    );
    assert_eq!(navigation.view, view);
}

#[test]
fn resize_preserves_aspect_and_reset_restores_initial_view() {
    let mut navigation = Navigation::default();
    for size in [Vec2::new(800.0, 600.0), Vec2::new(600.0, 800.0)] {
        let center = size * 0.5;
        assert_eq!(point(&navigation.view, center, size), Vec2::new(-0.5, 0.0));
        let dx = point(&navigation.view, center + Vec2::X, size) - Vec2::new(-0.5, 0.0);
        let dy = point(&navigation.view, center + Vec2::Y, size) - Vec2::new(-0.5, 0.0);
        assert!((dx.x + dy.y).abs() < 1e-6);
    }
    navigation.view = View::parse(["1", "1"], "3", 800, 1).unwrap();
    navigation.update(
        &input(vec![Event::Key {
            key: Key::Character('r'),
            pressed: true,
            repeat: false,
        }]),
        Vec2::splat(800.0),
        1.0,
    );
    assert_eq!(navigation.view, View::default());
}

#[test]
fn release_without_coordinates_or_in_compressed_history_ends_pan() {
    use wgame::typed_input::InputState;

    for compressed in [false, true] {
        let mut navigation = Navigation::default();
        let mut events = InputState::with_capacity(1);
        let size = Vec2::splat(800.0);
        events.push(Event::Button {
            button: Button::Primary,
            pressed: true,
            position: Some(size * 0.5),
        });
        navigation.update(&events.read(), size, 1.0);
        events.push(Event::Button {
            button: Button::Primary,
            pressed: false,
            position: None,
        });
        if !compressed {
            navigation.update(&events.read(), size, 1.0);
        }
        events.push(Event::Moved(Vec2::ZERO));
        navigation.update(&events.read(), size, 1.0);
        events.push(Event::Moved(size));
        navigation.update(&events.read(), size, 1.0);
        assert_eq!(navigation.view, View::default());
    }
}
