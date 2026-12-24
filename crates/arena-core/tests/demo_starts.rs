use arena_core::{
    demo_starts, Arena, ArenaConfig, CompetitionMode, CompetitionRules, ConfigError, FoodSchedule,
    MatchState, Position,
};
use std::collections::HashSet;

fn verify(w: u16, h: u16, n: usize, len: usize) {
    let starts = demo_starts(w, h, n, len).unwrap_or_else(|e| panic!("{w}x{h}, {n} x {len}: {e}"));
    assert_eq!(starts.len(), n);
    assert_eq!(starts, demo_starts(w, h, n, len).unwrap());
    let mut reserved = HashSet::new();
    let mut food = Vec::new();
    let in_bounds = |p: &Position| p.x >= 0 && p.y >= 0 && p.x < i32::from(w) && p.y < i32::from(h);
    for s in &starts {
        assert_eq!(s.segments.len(), len);
        for p in &s.segments {
            assert!(in_bounds(p));
            assert!(reserved.insert(*p));
        }
        let target = s.segments[0].stepped(s.direction).unwrap();
        assert!(in_bounds(&target));
        assert!(reserved.insert(target)); // no current body or another first target
        food.push(target);
    }
    let config = ArenaConfig {
        width: w,
        height: h,
        starting_snakes: starts,
        initial_food: food,
        initial_snake_length: len,
        max_steps: 10,
        end_when_one_snake_remains: n > 1,
        ..ArenaConfig::default()
    };
    let rules = CompetitionRules {
        mode: CompetitionMode::Survival,
        length_advantage: false,
        food: FoodSchedule {
            initial: n,
            minimum: n,
            maximum: n,
            period: 0,
        },
        energy: None,
        respawn_delay: None,
        food_goal: None,
    };
    config.validate().unwrap();
    let mut a = Arena::new_competition(config, 1, rules).unwrap();
    a.start().unwrap();
    let report = a.step(&[]).unwrap();
    assert_eq!(report.moved.len(), n);
    assert_eq!(report.ate_food.len(), n);
    assert!(report.died.is_empty());
    assert_eq!(a.snapshot().survivors, n);
    assert!(a.snakes().iter().all(|s| s.len() == len + 1));
    assert_eq!(a.state(), MatchState::Running);
}

#[test]
fn narrow_small_fields_pack_every_feasible_default_demo_count() {
    // At length 3, each footprint has exactly four cells. On the allowed
    // smallest boards the mixed-direction fallback achieves the area bound.
    for w in 4..=8 {
        for h in 4..=8 {
            let capacity = usize::from(w * h / 4).min(8);
            for n in 1..=capacity {
                verify(w, h, n, 3);
            }
            for n in (capacity + 1)..=8 {
                assert_eq!(
                    demo_starts(w, h, n, 3),
                    Err(ConfigError::InvalidDemoPlacement)
                );
            }
        }
    }
}

#[test]
fn presets_and_rectangles_support_one_through_eight_students() {
    for (w, h) in [
        (8, 8),
        (20, 20),
        (40, 40),
        (4, 40),
        (40, 4),
        (20, 32),
        (32, 20),
    ] {
        for n in 1..=8 {
            verify(w, h, n, 3);
        }
    }
}

#[test]
fn arbitrary_lengths_lengths_and_invalid_parameters() {
    for (w, h, n, len) in [
        (4, 4, 8, 1),
        (4, 8, 8, 2),
        (20, 8, 8, 5),
        (40, 40, 8, 12),
        (4, 40, 4, 35),
    ] {
        verify(w, h, n, len);
    }
    for (w, h) in [(3, 20), (20, 3), (41, 20), (20, 41)] {
        assert_eq!(demo_starts(w, h, 1, 3), Err(ConfigError::InvalidDimensions));
    }
    for (n, len) in [
        (0, 3),
        (9, 3),
        (1, 0),
        (1, 4),
        (5, 3),
        (usize::MAX, usize::MAX),
    ] {
        assert_eq!(
            demo_starts(4, 4, n, len),
            Err(ConfigError::InvalidDemoPlacement)
        );
    }
}

#[test]
fn one_starts_near_center_and_two_are_well_separated() {
    let one = demo_starts(40, 40, 1, 3).unwrap();
    let h = one[0].segments[0];
    assert!((h.x - 20).abs() <= 2 && (h.y - 20).abs() <= 2);
    let two = demo_starts(40, 40, 2, 3).unwrap();
    let a = two[0].segments[0];
    let b = two[1].segments[0];
    assert!((a.x - b.x).abs() >= 30 && (a.y - b.y).abs() >= 30);
}
