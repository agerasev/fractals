use super::*;
use crate::camera::{Camera, parse_decimal};

fn builder(re: &str, im: &str, bits: usize, limit: u32) -> Builder {
    Builder::new(
        7,
        &Complex {
            re: parse_decimal(re, bits).unwrap(),
            im: parse_decimal(im, bits).unwrap(),
        },
        bits,
        limit,
    )
    .unwrap()
}

#[test]
fn exact_cycle_and_escape_include_zero_and_terminal_sample() {
    let mut cycle = builder("-1", "0", 256, 100);
    cycle.advance(7, Duration::from_secs(1));
    assert_eq!(cycle.status(), Status::Complete);
    assert_eq!(cycle.samples().len(), 101);
    for (index, sample) in cycle.samples().iter().enumerate() {
        assert_eq!(sample.im.mantissa, 0.0);
        assert_eq!(sample.re.mantissa, if index % 2 == 0 { 0.0 } else { -0.5 });
    }
    let mut escape = builder("1", "1", 256, 100);
    escape.advance(7, Duration::from_secs(1));
    assert_eq!(escape.status(), Status::Escaped);
    assert_eq!(escape.iterations(), 5);
    // Integer recurrence: 1+i, 1+3i, -7+7i, 1-97i, -9407-193i.
    assert_eq!(escape.current().re, Float::from(-9407));
    assert_eq!(escape.current().im, Float::from(-193));
}

#[test]
fn slice_boundaries_do_not_change_orbit_and_stale_jobs_stop() {
    let mut whole = builder("-0.12", "0.74", 256, 512);
    let mut sliced = builder("-0.12", "0.74", 256, 512);
    whole.advance(7, Duration::from_secs(10));
    for _ in 0..512 {
        sliced.advance(7, Duration::from_nanos(1));
    }
    assert_eq!(whole.status(), Status::Complete);
    assert_eq!(whole.samples(), sliced.samples());
    assert_eq!(whole.current(), sliced.current());
    let mut stale = builder("-0.12", "0.74", 256, 512);
    stale.advance(7, Duration::ZERO);
    assert_eq!(stale.iterations(), 0);
    stale.advance(7, Duration::from_nanos(1));
    let count = stale.samples().len();
    stale.advance(8, Duration::from_secs(1));
    assert_eq!(stale.status(), Status::Cancelled);
    stale.advance(7, Duration::from_secs(1));
    assert_eq!(stale.samples().len(), count);
}

#[test]
fn tiny_samples_keep_their_exponent_and_match_higher_precision() {
    let camera = Camera::parse(["1e-2000", "-1e-2000"], "1e-2001", 800, 9).unwrap();
    let mut orbit = Builder::new(1, camera.center(), camera.precision(), 3).unwrap();
    orbit.advance(1, Duration::from_secs(1));
    let sample = orbit.samples()[1];
    assert!(sample.re.exponent < -6000);
    assert!(sample.re.mantissa >= 0.5 && sample.re.mantissa < 1.0);
    assert_eq!(sample.re.exponent, sample.im.exponent);
    assert_eq!(sample.re.mantissa, -sample.im.mantissa);
    let mut normal = builder("-0.12", "0.74", 256, 1000);
    let mut high = builder("-0.12", "0.74", 1024, 1000);
    normal.advance(7, Duration::from_secs(5));
    high.advance(7, Duration::from_secs(5));
    assert_eq!(normal.samples(), high.samples());
}

#[test]
fn limits_and_empty_orbits_are_explicit() {
    let point = Camera::default().center().clone();
    assert!(matches!(
        Builder::new(1, &point, 256, MAX_ORBIT_ITERATIONS + 1),
        Err(ReferenceError::Limit)
    ));
    assert!(matches!(
        Builder::new(1, &point, 100_000, 1),
        Err(ReferenceError::Camera(CameraError::Precision))
    ));
    let empty = Builder::new(1, &point, 256, 0).unwrap();
    assert_eq!(empty.status(), Status::Complete);
    assert_eq!(empty.samples().len(), 1);
}
