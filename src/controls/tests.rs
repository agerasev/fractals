use super::*;

fn layout(
    context: &egui::Context,
    controls: &mut Controls,
    view: &mut View,
    settings: &mut Settings,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let mut output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1200.0, 800.0),
            )),
            events,
            ..Default::default()
        },
        |ui| {
            controls.show(ui, view, settings);
            controls.handle_shortcut(ui.ctx());
        },
    );
    output.textures_delta.clear();
    output
}

fn pointer_events(position: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(position),
        egui::Event::PointerButton {
            pos: position,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        },
    ]
}

#[test]
fn a_stop_color_picker_opens_and_edits_only_its_stop() {
    let context = egui::Context::default();
    let mut controls = Controls::default();
    let mut view = View::default();
    let mut settings = Settings::default();
    let original = settings.clone();
    // Let the grid settle, then locate the actual painted swatch, avoiding
    // assumptions about font metrics, row spacing, or panel padding.
    layout(&context, &mut controls, &mut view, &mut settings, vec![]);
    let output = layout(&context, &mut controls, &mut view, &mut settings, vec![]);
    let [r, g, b] = settings.palette.stops()[1].color;
    let position = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect) if rect.fill == Color32::from_rgb(r, g, b) => {
                Some(rect.rect.center())
            }
            _ => None,
        })
        .expect("palette swatch must be visible");
    layout(
        &context,
        &mut controls,
        &mut view,
        &mut settings,
        pointer_events(position, true),
    );
    layout(
        &context,
        &mut controls,
        &mut view,
        &mut settings,
        pointer_events(position, false),
    );
    assert!(egui::Popup::is_any_open(&context));
    let output = layout(&context, &mut controls, &mut view, &mut settings, vec![]);
    let square = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect)
                if rect.brush.is_some()
                    && rect.rect.width() > 100.0
                    && (rect.rect.width() - rect.rect.height()).abs() < 1.0 =>
            {
                Some(rect.rect)
            }
            _ => None,
        })
        .expect("color picker must show its saturation/value square");
    let point = square.min + square.size() * egui::vec2(0.3, 0.25);
    layout(
        &context,
        &mut controls,
        &mut view,
        &mut settings,
        pointer_events(point, true),
    );
    layout(
        &context,
        &mut controls,
        &mut view,
        &mut settings,
        pointer_events(point, false),
    );
    assert_ne!(
        settings.palette.stops()[1].color,
        original.palette.stops()[1].color
    );
    for (index, stop) in settings.palette.stops().iter().enumerate() {
        assert_eq!(stop.position, original.palette.stops()[index].position);
        if index != 1 {
            assert_eq!(*stop, original.palette.stops()[index]);
        }
    }
    assert_eq!(view, View::default());
    assert_eq!(settings.max_iterations, original.max_iterations);
}

#[test]
fn collapsing_and_reopening_preserves_settings_and_restores_canvas_space() {
    let context = egui::Context::default();
    let mut controls = Controls::default();
    let mut view = View::default();
    let mut settings = Settings {
        max_iterations: 128,
        ..Default::default()
    };
    settings.palette.set_count(MAX_STOPS);
    let expected = settings.clone();
    let mut widths = Vec::new();
    for expanded in [true, false, true] {
        controls.expanded = expanded;
        let mut remaining = 0.0;
        let mut output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200.0, 800.0),
                )),
                ..Default::default()
            },
            |ui| {
                controls.show(ui, &mut view, &mut settings);
                remaining = ui.available_width();
            },
        );
        output.textures_delta.clear();
        assert_eq!(settings, expected);
        widths.push(remaining);
    }
    assert_eq!(widths[1], 1200.0);
    assert!(widths[1] > widths[0] + 200.0);
    assert!((widths[0] - widths[2]).abs() < 1.0);
}

fn panel_key(pressed: bool, repeat: bool) -> egui::Event {
    egui::Event::Key {
        key: egui::Key::P,
        physical_key: Some(egui::Key::P),
        pressed,
        repeat,
        modifiers: egui::Modifiers::default(),
    }
}

#[test]
fn p_toggles_the_panel_once_per_press() {
    let context = egui::Context::default();
    let mut controls = Controls::default();
    let mut view = View::default();
    let mut settings = Settings::default();
    for (events, expanded) in [
        (vec![panel_key(true, false)], false),
        (vec![panel_key(true, true)], false),
        (vec![panel_key(false, false)], false),
        (vec![panel_key(true, false)], true),
    ] {
        layout(&context, &mut controls, &mut view, &mut settings, events);
        assert_eq!(controls.expanded, expanded);
    }
}

#[test]
fn p_works_with_canvas_focus_but_does_not_interrupt_text_entry() {
    for text_entry in [false, true] {
        let context = egui::Context::default();
        let mut controls = Controls::default();
        let mut text = String::new();
        // Establish focus before sending the key, just as a mouse click would.
        for events in [
            vec![],
            vec![panel_key(true, false), egui::Event::Text("p".into())],
        ] {
            let mut output = context.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    let response = if text_entry {
                        ui.text_edit_singleline(&mut text)
                    } else {
                        ui.interact(
                            ui.available_rect_before_wrap(),
                            egui::Id::unique("test-canvas"),
                            egui::Sense::click_and_drag(),
                        )
                    };
                    response.request_focus();
                    controls.handle_shortcut(ui.ctx());
                },
            );
            output.textures_delta.clear();
        }
        assert_eq!(controls.expanded, text_entry);
        assert_eq!(text, if text_entry { "p" } else { "" });
    }
}

#[test]
fn decimal_coordinate_entry_commits_on_enter_and_rejects_invalid_span() {
    let context = egui::Context::default();
    let mut controls = Controls::default();
    let mut view = View::default();
    let mut settings = Settings::default();
    let original_center = view.center().clone();
    for text in ["1e-100", "0", "-1"] {
        layout(&context, &mut controls, &mut view, &mut settings, vec![]);
        let output = layout(&context, &mut controls, &mut view, &mut settings, vec![]);
        let contents = &controls.view_editor.fields[2];
        let position = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(shape) if shape.galley.text() == contents => {
                    Some(shape.pos + egui::vec2(5.0, 5.0))
                }
                _ => None,
            })
            .expect("span text must be visible");
        for pressed in [true, false] {
            layout(
                &context,
                &mut controls,
                &mut view,
                &mut settings,
                pointer_events(position, pressed),
            );
        }
        let before = view.clone();
        layout(
            &context,
            &mut controls,
            &mut view,
            &mut settings,
            vec![
                egui::Event::Key {
                    key: egui::Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers {
                        ctrl: true,
                        command: true,
                        ..Default::default()
                    },
                },
                egui::Event::Text(text.into()),
            ],
        );
        assert_eq!(view, before, "typing must not apply an incomplete decimal");
        layout(
            &context,
            &mut controls,
            &mut view,
            &mut settings,
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::default(),
            }],
        );
        assert_eq!(view.center(), &original_center);
        if text == "1e-100" {
            assert_eq!(
                view.vertical_span(),
                &fractals::camera::parse_decimal(text, 128).unwrap()
            );
            assert!(view.precision() >= 384);
            assert!(controls.view_editor.error.is_none());
        } else {
            assert_eq!(view, before);
            assert!(controls.view_editor.error.is_some());
        }
    }
}

fn coordinate_position(output: &egui::FullOutput, text: &str) -> egui::Pos2 {
    output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(shape) if shape.galley.text() == text => {
                Some(shape.pos + egui::vec2(5.0, 5.0))
            }
            _ => None,
        })
        .expect("coordinate text must be visible")
}

fn enter_key() -> egui::Event {
    egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }
}

#[test]
fn coordinate_focus_without_edits_preserves_all_bits_and_external_navigation() {
    let context = egui::Context::default();
    let mut controls = Controls::default();
    let mut view = View::parse(
        [
            "-0.74364388703715100000000000000000000000001",
            "0.13182590420533",
        ],
        "1e-400",
        800,
        9,
    )
    .unwrap();
    let mut settings = Settings::default();
    for navigate_while_focused in [false, true] {
        layout(&context, &mut controls, &mut view, &mut settings, vec![]);
        let output = layout(&context, &mut controls, &mut view, &mut settings, vec![]);
        assert!(controls.view_editor.fields.iter().all(|s| s.len() <= 28));
        let position = coordinate_position(&output, &controls.view_editor.fields[0]);
        for pressed in [true, false] {
            layout(
                &context,
                &mut controls,
                &mut view,
                &mut settings,
                pointer_events(position, pressed),
            );
        }
        assert_eq!(
            controls.view_editor.fields[0],
            fractals::camera::format_decimal(&view.center().re)
        );
        assert!(controls.view_editor.fields[0].len() > 400);
        if navigate_while_focused {
            view.pan([3.0, -1.0], 800, 9).unwrap();
        }
        let before = view.clone();
        layout(
            &context,
            &mut controls,
            &mut view,
            &mut settings,
            vec![enter_key()],
        );
        assert_eq!(view, before);
        assert_eq!(view.precision(), before.precision());
        assert!(controls.view_editor.fields[0].len() <= 28);
    }
}

#[test]
fn compact_coordinate_layout_stays_bounded_after_deep_then_shallow_zoom() {
    let context = egui::Context::default();
    let mut controls = Controls::default();
    let mut view = View::parse(["-0.12", "0.74"], "1e-19000", 800, 9).unwrap();
    let bits = view.precision();
    assert!(bits > 60_000);
    let mut settings = Settings::default();
    // Include a tiny exponent: previewing it must not underflow through f64.
    layout(&context, &mut controls, &mut view, &mut settings, vec![]);
    assert!(controls.view_editor.fields[2].contains("e-19000"));
    view.edit(2, "3", 800, 9).unwrap();
    for _ in 0..3 {
        view.pan([4.0, 0.0], 800, 9).unwrap();
        let before = view.clone();
        layout(&context, &mut controls, &mut view, &mut settings, vec![]);
        assert!(controls.view_editor.fields.iter().all(|s| s.len() <= 28));
        assert_eq!(view, before);
        assert_eq!(view.precision(), bits);
    }
}
