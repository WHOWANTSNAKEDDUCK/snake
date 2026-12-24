use arena_core::{
    demo_starts, Arena, ArenaConfig, ArenaError, BotAction, CompetitionMode, CompetitionRules,
    DeathReason, Direction, FoodSchedule, MatchState, Position, RandomSource, RelativeObservation,
    SeededRng, SnakeConfig, SnakeId, SnakeStatus,
};
use std::collections::{BTreeMap, HashSet};

fn pos(x: i32, y: i32) -> Position {
    Position::new(x, y)
}
fn rules(count: usize) -> CompetitionRules {
    CompetitionRules {
        mode: CompetitionMode::Survival,
        length_advantage: false,
        food: FoodSchedule {
            initial: count,
            minimum: count,
            maximum: count,
            period: 0,
        },
        energy: None,
        respawn_delay: None,
        food_goal: None,
    }
}
fn start(config: ArenaConfig, seed: u64, count: usize) -> Arena {
    let mut a = Arena::new_competition(config, seed, rules(count)).unwrap();
    a.start().unwrap();
    a
}

#[test]
fn runtime_disqualification_removes_multiple_bodies_before_collision_phase() {
    for reverse in [false, true] {
        let mut starts = vec![
            SnakeConfig::straight("failed_head", pos(3, 3), 2, Direction::Up).unwrap(),
            SnakeConfig::straight("failed_body", pos(5, 3), 2, Direction::Down).unwrap(),
            SnakeConfig::straight("mover_head", pos(2, 3), 1, Direction::Down).unwrap(),
            SnakeConfig::straight("mover_body", pos(5, 1), 1, Direction::Right).unwrap(),
        ];
        if reverse {
            starts.reverse();
        }
        let ids: BTreeMap<_, _> = starts
            .iter()
            .enumerate()
            .map(|(i, s)| (s.name.clone(), SnakeId(i as u32 + 1)))
            .collect();
        let mut a = start(
            ArenaConfig {
                width: 8,
                height: 8,
                starting_snakes: starts,
                ..ArenaConfig::default()
            },
            4,
            0,
        );
        let before = a.snapshot();
        // Decisions are taken before runtime failures have been applied. The
        // old immutable view can legitimately see those two snakes.
        let v = RelativeObservation::from_snapshot(&before, ids["mover_head"], 7, false).unwrap();
        assert!(v
            .opponents
            .iter()
            .any(|o| o.id == ids["failed_head"] && o.head.is_some()));
        let mut fail = vec![ids["failed_head"], ids["failed_body"]];
        let mut moves = vec![
            BotAction {
                snake_id: ids["mover_head"],
                direction: Direction::Right,
            },
            BotAction {
                snake_id: ids["mover_body"],
                direction: Direction::Down,
            },
        ];
        if reverse {
            fail.reverse();
            moves.reverse();
        }
        let report = a.step_with_disqualified(&moves, &fail).unwrap();
        let after = a.snapshot();
        assert_eq!(report.moved.len(), 2);
        assert_eq!(report.died.len(), 2);
        for id in fail {
            let s = a.snakes().iter().find(|s| s.id() == id).unwrap();
            assert_eq!(s.death_reason(), Some(&DeathReason::BotFailure));
            assert!(after
                .snakes
                .iter()
                .find(|s| s.id == id)
                .unwrap()
                .segments
                .is_empty());
        }
        let x = after
            .snakes
            .iter()
            .find(|s| s.id == ids["mover_head"])
            .unwrap();
        let y = after
            .snakes
            .iter()
            .find(|s| s.id == ids["mover_body"])
            .unwrap();
        assert_eq!(x.head, pos(3, 3));
        assert_eq!(y.head, pos(5, 2));
        assert_eq!(x.status, SnakeStatus::Alive);
        assert_eq!(y.status, SnakeStatus::Alive);
        assert!(RelativeObservation::from_snapshot(&after, x.id, 7, false)
            .unwrap()
            .opponents
            .iter()
            .all(|o| o.id == y.id));
    }
}

#[test]
fn seeded_stress_actions_and_errors_are_atomic_deterministic_and_geometrically_valid() {
    let mut ticks = 0;
    for seed in 0..128 {
        let mut rng = SeededRng::new(seed);
        let w = 4 + (rng.next_u64() % 17) as u16;
        let h = 4 + (rng.next_u64() % 17) as u16;
        let len = 1 + (rng.next_u64() % u64::from(w.min(h).min(5) - 1)) as usize;
        let span = len + 1;
        let cap = (usize::from(w) / span * usize::from(h))
            .max(usize::from(h) / span * usize::from(w))
            .min(8);
        let n = 1 + (rng.next_u64() % (cap as u64)) as usize;
        let starts = demo_starts(w, h, n, len).unwrap();
        let mut reserved = HashSet::new();
        for s in &starts {
            reserved.extend(s.segments.iter().copied());
            reserved.insert(s.segments[0].stepped(s.direction).unwrap());
        }
        let count = (rng.next_u64() % 7) as usize;
        let obstacles: Vec<_> = (0..i32::from(h))
            .flat_map(|y| (0..i32::from(w)).map(move |x| pos(x, y)))
            .filter(|p| !reserved.contains(p) && rng.next_u64() % 23 == 0)
            .collect();
        let config = ArenaConfig {
            width: w,
            height: h,
            max_steps: 80,
            starting_snakes: starts,
            initial_snake_length: len,
            obstacles,
            end_when_one_snake_remains: n > 1,
            ..ArenaConfig::default()
        };
        let mut a = start(config.clone(), seed, count);
        let mut b = start(config, seed, count);
        while a.state() != MatchState::Finished {
            ticks += 1;
            let before = a.snapshot();
            let alive: Vec<_> = before
                .snakes
                .iter()
                .filter(|s| s.status == SnakeStatus::Alive)
                .collect();
            let mut disq = Vec::new();
            let mut actions = Vec::new();
            for s in &alive {
                if rng.next_u64() % 41 == 0 {
                    disq.push(s.id);
                } else if rng.next_u64() % 5 != 0 {
                    actions.push(BotAction {
                        snake_id: s.id,
                        direction: Direction::ALL[(rng.next_u64() % 4) as usize],
                    });
                }
            }
            // Inject malformed batches before a valid tick, compare complete state
            // and event queue to a twin that never saw the bad requests.
            let x = alive[0].id;
            let test = BotAction {
                snake_id: x,
                direction: Direction::Up,
            };
            let pending = a.pending_event_count();
            assert_eq!(a.step(&[test, test]), Err(ArenaError::DuplicateAction(x)));
            assert_eq!(
                a.step_with_disqualified(&[], &[x, x]),
                Err(ArenaError::DuplicateDisqualification(x))
            );
            assert_eq!(
                a.step_with_disqualified(&[test], &[x]),
                Err(ArenaError::ActionForDisqualifiedSnake(x))
            );
            let unknown = SnakeId(u32::MAX);
            assert_eq!(
                a.step(&[
                    test,
                    BotAction {
                        snake_id: unknown,
                        direction: Direction::Up
                    }
                ]),
                Err(ArenaError::UnknownSnake(unknown))
            );
            assert_eq!(
                a.step_with_disqualified(&[], &[x, unknown]),
                Err(ArenaError::UnknownSnake(unknown))
            );
            if let Some(dead) = before
                .snakes
                .iter()
                .find(|s| s.status != SnakeStatus::Alive)
            {
                assert_eq!(
                    a.step(&[BotAction {
                        snake_id: dead.id,
                        direction: Direction::Up
                    }]),
                    Err(ArenaError::InactiveSnake(dead.id))
                );
            }
            assert_eq!(a.snapshot(), before);
            assert_eq!(a.pending_event_count(), pending);
            let report = a.step_with_disqualified(&actions, &disq).unwrap();
            let mut reversed_actions = actions.clone();
            reversed_actions.reverse();
            let mut reversed_disq = disq.clone();
            reversed_disq.reverse();
            assert_eq!(
                report,
                b.step_with_disqualified(&reversed_actions, &reversed_disq)
                    .unwrap()
            );
            assert_eq!(a.snapshot(), b.snapshot());
            assert_eq!(a.drain_events(), b.drain_events());
            assert_eq!(report.logical_step, before.logical_step + 1);
            assert!(report.respawned.is_empty());
            let after = a.snapshot();
            let mut occupied: HashSet<Position> = after.obstacles.iter().copied().collect();
            let in_bounds =
                |p: Position| p.x >= 0 && p.y >= 0 && p.x < i32::from(w) && p.y < i32::from(h);
            for s in &after.snakes {
                let old = before.snakes.iter().find(|z| z.id == s.id).unwrap();
                if s.status != SnakeStatus::Alive {
                    assert!(s.segments.is_empty());
                    assert_eq!(s.length, old.length);
                    continue;
                }
                assert_eq!(old.status, SnakeStatus::Alive);
                let mut dir = actions
                    .iter()
                    .find(|x| x.snake_id == s.id)
                    .map_or(old.direction, |x| x.direction);
                if dir == old.direction.opposite() {
                    dir = old.direction;
                }
                assert_eq!(s.direction, dir);
                assert_eq!(s.head, old.head.stepped(dir).unwrap());
                let grew = report.ate_food.contains(&s.id);
                assert_eq!(s.length, old.length + usize::from(grew));
                assert_eq!(s.length, s.segments.len());
                let mut expected = vec![s.head];
                expected.extend(old.segments.iter().copied());
                expected.truncate(s.length);
                assert_eq!(s.segments, expected);
                assert_eq!(s.food_eaten, old.food_eaten + u32::from(grew));
                for p in &s.segments {
                    assert!(in_bounds(*p));
                    assert!(occupied.insert(*p));
                }
            }
            let free = usize::from(w * h) - occupied.len();
            assert_eq!(after.food.len(), count.min(free));
            for f in &after.food {
                assert!(in_bounds(f.position));
                assert!(occupied.insert(f.position));
            }
        }
        let finished = a.snapshot();
        assert_eq!(a.step(&[]), Err(ArenaError::MatchFinished));
        assert_eq!(a.snapshot(), finished);
        a.restart().unwrap();
        b.restart().unwrap();
        assert_eq!(a.snapshot(), b.snapshot());
    }
    eprintln!("core stress: {ticks} valid randomized ticks");
    assert!(ticks > 256, "{ticks} valid randomized ticks");
}
