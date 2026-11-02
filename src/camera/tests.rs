use super::*;

#[test]
fn deep_decimal_import_survives_tiny_movement_and_cursor_zoom() {
    let mut camera = Camera::parse(
        [
            "-0.7436438870371510000000000000000000000000000000000001",
            "0.13182590420533",
        ],
        "1e-400",
        1200,
        27,
    )
    .unwrap();
    assert!(camera.precision() >= 1408);
    assert_ne!(camera.vertical_span(), &Float::ZERO);
    assert_eq!(camera.vertical_span().to_f64().value(), 0.0);
    let original = camera.clone();
    camera.pan([1.0, -2.0], 1200, 27).unwrap();
    assert_ne!(camera.center(), original.center());
    let displacement = &original.center.re - &camera.center.re;
    let expected = original.vertical_span() / 1200_u32;
    let relative_error = ((displacement - &expected) / &expected)
        .to_f64()
        .value()
        .abs();
    assert!(relative_error < 1e-18, "{relative_error}");
    let point = [230.0, 170.0];
    let size = [1600, 1200];
    let anchor = camera.point_at(point, size).unwrap();
    camera.zoom(point, size, 0.5, 27).unwrap();
    let after = camera.point_at(point, size).unwrap();
    for error in [&anchor.re - &after.re, &anchor.im - &after.im] {
        assert!((error / camera.vertical_span()).to_f64().value().abs() < 1e-18);
    }
    let bits = camera.precision();
    camera.zoom(point, size, 4.0, 1).unwrap();
    assert!(camera.precision() >= bits);
}

#[test]
fn precision_accounts_for_supersamples_and_growth_before_motion() {
    let mut camera = Camera::parse(["-0.75", "0.1"], "1e-56", 1, 1).unwrap();
    let initial = camera.precision();
    camera.prepare(2160, 27).unwrap();
    assert!(camera.precision() > initial);
    let before = camera.center().clone();
    camera.pan([1.0 / 27.0, 0.0], 2160, 27).unwrap();
    assert_ne!(&before, camera.center());
}

#[test]
fn decimal_round_trip_uses_original_precision_and_never_f64() {
    for (text, bits) in [
        ("-0.1234567890123456789012345678901234567890123456789", 256),
        ("1e-2000", 1024),
        ("0", 128),
        ("0.123456789123456789", 137),
    ] {
        let value = parse_decimal(text, bits).unwrap();
        assert_eq!(parse_decimal(&format_decimal(&value), bits).unwrap(), value);
    }
    let value = parse_decimal("0.1000000000000000000000000000000000000001", 256).unwrap();
    assert_ne!(value, parse_decimal("0.1", 256).unwrap());
}

#[test]
fn invalid_edits_are_atomic_and_untouched_fields_are_exact() {
    let mut camera = Camera::default();
    let original = camera.clone();
    for (field, text) in [
        (0, "NaN"),
        (0, "inf"),
        (2, "0"),
        (2, "-1"),
        (2, "9"),
        (0, "1e100000000"),
        (2, "1e-20000"),
    ] {
        assert!(camera.edit(field, text, 800, 9).is_err(), "{text}");
        assert_eq!(camera, original);
    }
    camera.edit(2, "1e-100", 800, 9).unwrap();
    assert_eq!(camera.center(), original.center());
    let before = camera.clone();
    assert!(
        camera
            .zoom([0.0, 0.0], [800, 600], f64::INFINITY, 9)
            .is_err()
    );
    assert_eq!(camera, before);
    assert_eq!(camera.prepare(0, 1), Err(CameraError::Geometry));
}

#[test]
fn zoom_out_clamp_keeps_scale_precision() {
    let mut camera = Camera::default();
    camera.zoom([400.0, 300.0], [800, 600], 10.0, 1).unwrap();
    assert_eq!(camera.vertical_span(), &Float::from(8));
    assert_eq!(camera.vertical_span().precision(), MIN_PRECISION);
    camera.zoom([400.0, 300.0], [800, 600], 0.9, 1).unwrap();
    assert_eq!(camera.vertical_span().precision(), MIN_PRECISION);
}

#[test]
fn integer_decimal_formatting_matches_generic_conversion_and_round_trips() {
    for (text, bits) in [
        ("-0.12345678901234567890123456789", 137),
        ("0.12", 1024),
        ("1e-400", 128),
        ("-1e-2000", 256),
        ("987654321123456789", 128),
        ("0", 128),
    ] {
        let value = parse_decimal(text, bits).unwrap();
        let formatted = format_decimal(&value);
        let digits = bits.saturating_mul(30103).div_ceil(100_000) + 2;
        let generic = format!(
            "{:e}",
            value.clone().with_base_and_precision::<10>(digits).value()
        );
        assert_eq!(formatted, generic, "{text}/{bits}");
        assert_eq!(parse_decimal(&formatted, bits).unwrap(), value);
    }
    let value = Float::from_parts(12345.into(), 37)
        .with_precision(128)
        .value();
    assert_eq!(parse_decimal(&format_decimal(&value), 128).unwrap(), value);
    let negative_zero = Float::try_from(-0.0).unwrap().with_precision(128).value();
    assert_eq!(format_decimal(&negative_zero), "-0e0");
}
