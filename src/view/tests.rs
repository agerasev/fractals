use super::*;

fn input(events: Vec<Event>) -> CanvasInput {
    let mut input = CanvasInput::default();
    input.events = events;
    input
}

#[test]
fn zoom_preserves_cursor_anchor_at_high_dpi() {
    let mut navigation = Navigation::default();
    let size = Vec2::new(1600.0, 1200.0);
    let pointer = Vec2::new(230.0, 170.0);
    let before = navigation.view.point_at(pointer * 2.0, size);
    navigation.update(
        &input(vec![
            Event::Moved(pointer),
            Event::Scroll(Vec2::new(0.0, 120.0)),
        ]),
        size,
        2.0,
    );
    assert!(navigation.view.vertical_span < View::default().vertical_span);
    assert!(before.abs_diff_eq(navigation.view.point_at(pointer * 2.0, size), 1e-6));
}

#[test]
fn drag_follows_pointer_and_cancellation_ends_capture() {
    let mut navigation = Navigation::default();
    let size = Vec2::new(1600.0, 1200.0);
    let start = Vec2::new(200.0, 150.0);
    let end = start + Vec2::new(40.0, 20.0);
    let anchor = navigation.view.point_at(start * 2.0, size);
    navigation.update(
        &input(vec![
            Event::Button {
                button: Button::Primary,
                pressed: true,
                position: start,
            },
            Event::Moved(end),
        ]),
        size,
        2.0,
    );
    assert!(anchor.abs_diff_eq(navigation.view.point_at(end * 2.0, size), 1e-6));
    let view = navigation.view;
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
        assert_eq!(
            navigation.view.point_at(center, size),
            navigation.view.center
        );
        let dx = navigation.view.point_at(center + Vec2::X, size) - navigation.view.center;
        let dy = navigation.view.point_at(center + Vec2::Y, size) - navigation.view.center;
        assert!((dx.x + dy.y).abs() < 1e-6);
    }
    navigation.view.center = Vec2::ONE;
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
