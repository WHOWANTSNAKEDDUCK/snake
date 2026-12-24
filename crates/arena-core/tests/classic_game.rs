use arena_core::{
    Arena, ArenaConfig, CompetitionMode, CompetitionRules, Direction, FoodSchedule, MatchEndReason,
    MatchState, Position, RelativeObservation, SnakeConfig, SnakeId, SnakeStatus,
};

fn pos(x: i32, y: i32) -> Position {
    Position::new(x, y)
}

fn straight(name: &str, x: i32, y: i32, length: usize, direction: Direction) -> SnakeConfig {
    SnakeConfig::straight(name, pos(x, y), length, direction).unwrap()
}

fn battle(
    starts: Vec<SnakeConfig>,
    food: Vec<Position>,
    mode: CompetitionMode,
    max_steps: u64,
) -> Arena {
    let rules = CompetitionRules {
        mode,
        length_advantage: true,
        food: FoodSchedule {
            initial: food.len(),
            minimum: 0,
            maximum: 100,
            period: 3,
        },
        // Old saved parameters are intentionally incompatible with the new game.
        energy: Some(1),
        respawn_delay: Some(1),
        food_goal: Some(1),
    };
    let config = ArenaConfig {
        width: 8,
        height: 8,
        max_steps,
        starting_snakes: starts,
        initial_food: food,
        ..ArenaConfig::default()
    };
    let mut arena = Arena::new_competition(config, 27, rules).unwrap();
    arena.start().unwrap();
    arena
}

#[test]
fn legacy_tags_all_start_the_same_classic_game_and_growth_requires_food() {
    for mode in [
        CompetitionMode::FoodHunt,
        CompetitionMode::Territory,
        CompetitionMode::Survival,
    ] {
        let mut a = battle(
            vec![
                straight("eater", 3, 2, 2, Direction::Right),
                straight("runner", 3, 5, 2, Direction::Right),
            ],
            vec![pos(4, 2)],
            mode,
            5,
        );
        let rules = a.rules().unwrap();
        assert_eq!(rules.mode, CompetitionMode::Survival);
        assert!(
            rules.energy.is_none() && rules.respawn_delay.is_none() && rules.food_goal.is_none()
        );
        assert!(!a.retains_bodies());
        assert!(!rules.length_advantage);
        assert_eq!(rules.food.minimum, 1);
        assert_eq!(rules.food.maximum, 1);
        assert_eq!(rules.food.period, 0);
        a.step(&[]).unwrap();
        assert_eq!(a.snakes()[0].len(), 3);
        assert_eq!(a.snakes()[1].len(), 2);
        assert_eq!(a.snakes()[0].food_eaten(), 1);
        assert_eq!(a.food().len(), 1);
        assert_eq!(a.state(), MatchState::Running); // food_goal ignored, no starvation
        a.step(&[]).unwrap();
        assert_eq!(a.snakes()[0].len(), 3);
        assert_eq!(a.snakes()[1].len(), 2);
    }
}

#[test]
fn dead_snake_leaves_no_board_cells_but_keeps_final_length_and_cannot_win() {
    let mut a = battle(
        vec![
            straight("long", 6, 2, 4, Direction::Right),
            straight("medium", 5, 5, 2, Direction::Up),
            straight("short", 1, 7, 1, Direction::Right),
        ],
        vec![pos(7, 2)],
        CompetitionMode::Survival,
        3,
    );
    a.step(&[]).unwrap();
    assert_eq!(a.snakes()[0].len(), 5);
    a.step(&[]).unwrap();
    assert_ne!(a.snakes()[0].status(), &SnakeStatus::Alive);
    assert!(!a.snakes()[0].awaiting_respawn());
    let snap = a.snapshot();
    assert_eq!(snap.snakes[0].length, 5);
    assert!(snap.snakes[0].segments.is_empty());
    let obs = RelativeObservation::from_snapshot(&snap, SnakeId(2), 3, a.retains_bodies()).unwrap();
    assert!(obs.opponents.iter().all(|other| other.id != SnakeId(1)));
    assert_eq!(obs.cell_at(pos(0, 1)), Some(arena_core::CellState::Empty));
    let report = a.step(&[]).unwrap();
    assert!(report.respawned.is_empty());
    assert_eq!(a.snakes()[1].head(), pos(5, 2)); // enters former corpse's cell
    let result = a.result().unwrap();
    assert_eq!(result.reason, MatchEndReason::StepLimit);
    assert_eq!(result.winner, Some(SnakeId(2))); // alive 2 beats dead 5
    assert_eq!(result.final_standings[0].length, 5);
}

#[test]
fn equal_living_lengths_have_no_tiebreaker_even_with_different_food_counts() {
    for reverse in [false, true] {
        let mut starts = vec![
            straight("eater", 3, 2, 2, Direction::Right),
            straight("runner", 3, 5, 3, Direction::Right),
        ];
        if reverse {
            starts.reverse();
        }
        let mut a = battle(starts, vec![pos(4, 2)], CompetitionMode::Survival, 1);
        a.step(&[]).unwrap();
        assert!(a
            .snakes()
            .iter()
            .all(|s| s.len() == 3 && s.status() == &SnakeStatus::Alive));
        assert_ne!(a.snakes()[0].food_eaten(), a.snakes()[1].food_eaten());
        assert_eq!(a.result().unwrap().winner, None);
    }
}

#[test]
fn simultaneous_elimination_of_unequal_lengths_has_no_winner() {
    let mut a = battle(
        vec![
            straight("long", 1, 2, 3, Direction::Left),
            straight("short", 6, 5, 1, Direction::Right),
        ],
        vec![],
        CompetitionMode::Survival,
        10,
    );
    a.step(&[]).unwrap();
    a.step(&[]).unwrap();
    let result = a.result().unwrap();
    assert_eq!(result.reason, MatchEndReason::AllEliminated);
    assert_eq!(result.winner, None);
    let r = a.rules().unwrap();
    assert!(r.ranking(&a.snakes()[0]) > r.ranking(&a.snakes()[1]));
    assert_eq!(a.snapshot().survivors, 0);
}

fn swap_match(
    length_a: usize,
    length_b: usize,
    advantage: bool,
    reverse: bool,
    third: bool,
) -> Arena {
    use arena_core::BotAction;
    let mut starts = vec![
        straight("a", 3, 3, length_a, Direction::Up),
        straight("b", 4, 3, length_b, Direction::Down),
    ];
    if third {
        starts.push(straight("c", 5, 3, 4, Direction::Up));
    }
    if reverse {
        starts.reverse();
    }
    let rules = CompetitionRules {
        mode: CompetitionMode::Survival,
        length_advantage: advantage,
        food: FoodSchedule {
            initial: 0,
            minimum: 0,
            maximum: 100,
            period: 3,
        },
        energy: None,
        respawn_delay: None,
        food_goal: None,
    };
    let actions: Vec<_> = starts
        .iter()
        .enumerate()
        .map(|(i, s)| BotAction {
            snake_id: SnakeId(i as u32 + 1),
            direction: if s.name == "a" {
                Direction::Right
            } else {
                Direction::Left
            },
        })
        .collect();
    let mut arena = Arena::new_competition(
        ArenaConfig {
            width: 8,
            height: 8,
            starting_snakes: starts,
            ..ArenaConfig::default()
        },
        47,
        rules,
    )
    .unwrap();
    arena.start().unwrap();
    arena.step(&actions).unwrap();
    arena
}

#[test]
fn unequal_head_swaps_eliminate_both_independently_of_participant_order() {
    use arena_core::DeathReason;
    for reverse in [false, true] {
        for (a, b) in [(3, 2), (1, 2)] {
            let arena = swap_match(a, b, true, reverse, false);
            assert!(arena
                .snakes()
                .iter()
                .all(|s| matches!(s.death_reason(), Some(DeathReason::HeadSwap { .. }))));
            assert_eq!(arena.result().unwrap().winner, None);
        }
    }
}
#[test]
fn equal_head_swaps_and_swaps_with_advantage_disabled_eliminate_both() {
    use arena_core::DeathReason;
    for (a, b, advantage) in [(2, 2, true), (3, 2, false)] {
        let arena = swap_match(a, b, advantage, false, false);
        assert!(arena
            .snakes()
            .iter()
            .all(|s| matches!(s.death_reason(), Some(DeathReason::HeadSwap { .. }))));
        assert_eq!(arena.result().unwrap().winner, None);
    }
}

#[test]
fn head_swap_cannot_cancel_death_in_a_collision_with_a_third_head() {
    use arena_core::DeathReason;
    for reverse in [false, true] {
        let arena = swap_match(3, 2, true, reverse, true);
        let a = arena.snakes().iter().find(|s| s.name() == "a").unwrap();
        let b = arena.snakes().iter().find(|s| s.name() == "b").unwrap();
        let c = arena.snakes().iter().find(|s| s.name() == "c").unwrap();
        assert_eq!(
            a.death_reason(),
            Some(&DeathReason::HeadCollision {
                position: pos(4, 3)
            })
        );
        assert_eq!(
            b.death_reason(),
            Some(&DeathReason::HeadSwap { other: a.id() })
        );
        // The third snake doesn't swap with the old head's owner. Its contact
        // with that occupied cell is still an ordinary body collision.
        assert_eq!(
            c.death_reason(),
            Some(&DeathReason::SnakeBody {
                position: pos(4, 3),
                owner: b.id()
            })
        );
        assert_eq!(arena.result().unwrap().winner, None);
    }
}

#[test]
fn shared_apple_contest_kills_all_and_preserves_that_apple() {
    use arena_core::{BotAction, DeathReason};
    let mut arena = battle(
        vec![
            straight("long", 3, 3, 3, Direction::Up),
            straight("short", 5, 3, 1, Direction::Down),
        ],
        vec![pos(4, 3)],
        CompetitionMode::Survival,
        10,
    );
    let report = arena
        .step(&[
            BotAction {
                snake_id: SnakeId(1),
                direction: Direction::Right,
            },
            BotAction {
                snake_id: SnakeId(2),
                direction: Direction::Left,
            },
        ])
        .unwrap();
    assert!(report.ate_food.is_empty());
    assert_eq!(report.died.len(), 2);
    assert_eq!(arena.food().len(), 1);
    assert_eq!(arena.food()[0].position, pos(4, 3));
    assert!(arena
        .snakes()
        .iter()
        .all(|s| matches!(s.death_reason(), Some(DeathReason::HeadCollision { .. }))));
    assert_eq!(arena.result().unwrap().winner, None);
}

#[test]
fn tail_may_be_entered_only_when_owner_moves_and_does_not_grow() {
    use arena_core::{BotAction, DeathReason};
    for growing in [false, true] {
        let mut arena = battle(
            vec![
                straight("owner", 4, 3, 2, Direction::Right),
                straight("follower", 3, 4, 1, Direction::Left),
            ],
            if growing { vec![pos(5, 3)] } else { vec![] },
            CompetitionMode::Survival,
            10,
        );
        arena
            .step(&[BotAction {
                snake_id: SnakeId(2),
                direction: Direction::Up,
            }])
            .unwrap();
        if growing {
            assert_eq!(
                arena.snakes()[1].death_reason(),
                Some(&DeathReason::SnakeBody {
                    position: pos(3, 3),
                    owner: SnakeId(1)
                })
            );
            assert_eq!(arena.snakes()[0].len(), 3);
        } else {
            assert_eq!(arena.snakes()[1].head(), pos(3, 3));
            assert_eq!(arena.snakes()[1].status(), &SnakeStatus::Alive);
            assert_eq!(arena.snakes()[0].len(), 2);
        }
    }
}

#[test]
fn stationary_tail_deaths_cascade_without_order_bias() {
    use arena_core::{BotAction, DeathReason};
    for reverse in [false, true] {
        let mut starts = vec![
            straight("edge", 7, 3, 2, Direction::Up),
            straight("middle", 6, 4, 2, Direction::Up),
            straight("last", 5, 5, 1, Direction::Up),
        ];
        if reverse {
            starts.reverse();
        }
        let actions: Vec<_> = (1..=3)
            .map(|id| BotAction {
                snake_id: SnakeId(id),
                direction: Direction::Right,
            })
            .collect();
        let mut a = battle(starts, vec![], CompetitionMode::Survival, 10);
        a.step(&actions).unwrap();
        let edge = a.snakes().iter().find(|s| s.name() == "edge").unwrap();
        let mid = a.snakes().iter().find(|s| s.name() == "middle").unwrap();
        let last = a.snakes().iter().find(|s| s.name() == "last").unwrap();
        assert_eq!(
            edge.death_reason(),
            Some(&DeathReason::Wall {
                position: pos(8, 3)
            })
        );
        assert_eq!(
            mid.death_reason(),
            Some(&DeathReason::SnakeBody {
                position: pos(7, 4),
                owner: edge.id()
            })
        );
        assert_eq!(
            last.death_reason(),
            Some(&DeathReason::SnakeBody {
                position: pos(6, 5),
                owner: mid.id()
            })
        );
        assert_eq!(a.result().unwrap().winner, None);
    }
}

#[test]
fn eliminated_snakes_rank_by_survival_ticks_before_length() {
    let mut a = battle(
        vec![
            straight("long", 6, 2, 3, Direction::Right),
            straight("short", 5, 4, 1, Direction::Right),
            straight("survivor", 1, 6, 1, Direction::Right),
        ],
        vec![],
        CompetitionMode::Survival,
        10,
    );
    for _ in 0..3 {
        a.step(&[]).unwrap();
    }
    let rules = a.rules().unwrap();
    let snakes = a.snakes();
    assert_eq!(snakes[0].len(), 3);
    assert_eq!(snakes[1].len(), 1);
    assert!(snakes[1].steps_alive() > snakes[0].steps_alive());
    assert!(rules.ranking(&snakes[2]) > rules.ranking(&snakes[1]));
    assert!(rules.ranking(&snakes[1]) > rules.ranking(&snakes[0]));
    assert_eq!(a.result().unwrap().winner, Some(snakes[2].id()));
}
