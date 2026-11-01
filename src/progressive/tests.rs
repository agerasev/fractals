use super::*;

#[test]
fn coarse_centers_are_symmetric_and_nested_for_odd_even_and_tiny_canvases() {
    for width in [1, 2, 3, 4, 73, 128, 129] {
        for height in [1, 2, 51, 128] {
            for lod in MIN_LOD..0 {
                let old = Grid::new([width, height], lod);
                let new = Grid::new([width, height], lod + 1);
                for (axis, extent) in [width, height].into_iter().enumerate() {
                    let center2 =
                        |g: Grid, i: u32| 2 * g.origin[axis] + (g.spacing * (2 * i + 1)) as i32;
                    assert_eq!(
                        center2(old, 0) + center2(old, old.size[axis] - 1),
                        2 * extent as i32
                    );
                    let fine_first = center2(new, 0);
                    for i in 0..old.size[axis] {
                        let delta = center2(old, i) - fine_first;
                        assert_eq!(delta % (2 * new.spacing) as i32, 0);
                    }
                    assert!(old.size[axis] <= extent);
                    assert!(new.size[axis] <= extent);
                }
                let visible = old.display_rect(
                    Rect {
                        origin: [0; 2],
                        size: old.size,
                    },
                    [width, height],
                );
                assert_eq!(
                    visible,
                    Some(Rect {
                        origin: [0; 2],
                        size: [width, height]
                    })
                );
            }
            assert_eq!(Grid::new([width, height], 0).origin, [0; 2]);
        }
    }
}

#[test]
fn supersampling_retains_every_old_center_and_adds_eight_children() {
    for lod in 1..=MAX_LOD {
        let old = 3_u32.pow(lod as u32 - 1);
        let new = old * 3;
        let mut reused = 0;
        for y in 0..new {
            for x in 0..new {
                // Pairwise reflection about the pixel center is exact.
                assert_eq!((2 * x + 1) + (2 * (new - 1 - x) + 1), 2 * new);
                if x % 3 == 1 && y % 3 == 1 {
                    assert_eq!((2 * x + 1) * old, (2 * (x / 3) + 1) * new);
                    assert_eq!((2 * y + 1) * old, (2 * (y / 3) + 1) * new);
                    reused += 1;
                }
            }
        }
        assert_eq!(reused, old * old);
        assert_eq!(new * new - reused, 8 * old * old);
    }
}

#[test]
fn patch_splitting_mid_accumulation_neither_duplicates_nor_loses_samples() {
    let grid = Grid::new([31, 19], 2);
    let mut patches = Patches::new(grid);
    let mut seen = vec![0_u8; (31 * 19 * 81) as usize];
    let budgets = [10_000, 7, 400, 3, 1000];
    for i in 0..100_000 {
        let Some(job) = patches.next(budgets[i % budgets.len()]) else {
            break;
        };
        assert!(job.work() <= budgets[i % budgets.len()]);
        assert!(job.end - job.begin <= 32);
        for y in job.rect.origin[1]..job.rect.origin[1] + job.rect.size[1] {
            for x in job.rect.origin[0]..job.rect.origin[0] + job.rect.size[0] {
                assert!(x < 31 && y < 19);
                for s in job.begin..job.end {
                    seen[((y * 31 + x) * 81 + s) as usize] += 1;
                }
            }
        }
        patches.complete(job);
    }
    assert!(patches.done());
    assert!(seen.into_iter().all(|n| n == 1));
}

#[test]
fn quality_and_budget_are_bounded_and_slow_batches_reduce_work() {
    assert_eq!(
        Quality {
            min_lod: -99,
            max_lod: 99,
            budget_ms: f32::NAN
        }
        .normalized(),
        Quality {
            min_lod: MIN_LOD,
            max_lod: MAX_LOD,
            budget_ms: 4.0
        }
    );
    assert_eq!(
        Quality {
            min_lod: 2,
            max_lod: -2,
            budget_ms: 0.0
        }
        .normalized(),
        Quality {
            min_lod: 2,
            max_lod: 2,
            budget_ms: 1.0
        }
    );
    let mut budget = Budget::new(64);
    let before = budget.work(4.0);
    budget.observe(before, Duration::from_millis(20));
    assert!(budget.work(4.0) < before);
    assert!(budget.work(8.0) > budget.work(4.0));
    for _ in 0..100 {
        let work = budget.work(4.0);
        budget.observe(work, Duration::from_millis(20));
    }
    assert_eq!(budget.work(4.0), MIN_BATCH_WORK as u32);
    let mut budget = Budget::new(512);
    for _ in 0..100 {
        budget.observe(100_000, Duration::ZERO);
    }
    assert!(budget.work(4.0) <= 131_072);
}
