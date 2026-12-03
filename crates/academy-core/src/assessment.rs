use arena_core::{MatchEndReason, MatchResult};
use serde::{Deserialize, Serialize};

use crate::{CriterionRule, CriterionSpec, ScenarioPosition};

/// Фактические измерения одного завершённого сценария.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioResult {
    pub scenario_id: String,
    pub steps: u64,
    pub head: ScenarioPosition,
    #[serde(default)]
    pub visited_cells: Vec<ScenarioPosition>,
    pub alive: bool,
    pub food_eaten: u32,
    pub score: u32,
    pub length: usize,
    pub execution_calls: u64,
    pub execution_error: Option<String>,
    pub match_result: Option<MatchResultData>,
}

/// Сериализуемая часть результата матча для локального progress JSON.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchResultData {
    pub reason: MatchEndReasonData,
    pub winner: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchEndReasonData {
    OneSurvivor,
    AllEliminated,
    StepLimit,
    ObjectiveCompleted,
    Manual,
}

impl From<&MatchResult> for MatchResultData {
    fn from(result: &MatchResult) -> Self {
        Self {
            reason: match result.reason {
                MatchEndReason::OneSurvivor => MatchEndReasonData::OneSurvivor,
                MatchEndReason::AllEliminated => MatchEndReasonData::AllEliminated,
                MatchEndReason::StepLimit => MatchEndReasonData::StepLimit,
                MatchEndReason::ObjectiveCompleted => MatchEndReasonData::ObjectiveCompleted,
                MatchEndReason::Manual => MatchEndReasonData::Manual,
            },
            winner: result.winner.map(|snake_id| snake_id.0),
        }
    }
}

/// Результат проверки одного критерия, с объяснением наблюдаемого результата.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CriterionResult {
    pub criterion_id: String,
    pub description: String,
    pub scenario_id: String,
    pub passed: bool,
    pub detail: String,
}

/// Полный отчёт о прохождении lesson assessment.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssessmentReport {
    pub passed: bool,
    pub scenarios: Vec<ScenarioResult>,
    pub criteria: Vec<CriterionResult>,
    pub execution_errors: Vec<String>,
}

impl AssessmentReport {
    /// Сопоставляет измеренные результаты с критериями из контента.
    pub fn evaluate(
        criteria: &[CriterionSpec],
        scenarios: Vec<ScenarioResult>,
        execution_errors: Vec<String>,
    ) -> Self {
        let results = criteria
            .iter()
            .map(|criterion| {
                let scenario = scenarios
                    .iter()
                    .find(|item| item.scenario_id == criterion.scenario_id);
                let (passed, detail) = scenario
                    .map(|scenario| evaluate_rule(&criterion.rule, scenario))
                    .unwrap_or((false, "Сценарий не был запущен.".to_owned()));
                CriterionResult {
                    criterion_id: criterion.id.clone(),
                    description: criterion.description.clone(),
                    scenario_id: criterion.scenario_id.clone(),
                    passed,
                    detail,
                }
            })
            .collect::<Vec<_>>();
        let passed = !results.is_empty() && results.iter().all(|criterion| criterion.passed);
        Self {
            passed,
            scenarios,
            criteria: results,
            execution_errors,
        }
    }
}

fn evaluate_rule(rule: &CriterionRule, scenario: &ScenarioResult) -> (bool, String) {
    match rule {
        CriterionRule::SurviveSteps { minimum } => {
            let passed = scenario.steps >= *minimum;
            (
                passed,
                format!("Выполнено {} из {minimum} шагов.", scenario.steps),
            )
        }
        CriterionRule::FoodEaten { minimum } => {
            let passed = scenario.food_eaten >= *minimum;
            (
                passed,
                format!("Съедено {} из {minimum} объектов еды.", scenario.food_eaten),
            )
        }
        CriterionRule::ScoreAtLeast { minimum } => {
            let passed = scenario.score >= *minimum;
            (
                passed,
                format!("Набрано {} из {minimum} очков.", scenario.score),
            )
        }
        CriterionRule::LengthAtLeast { minimum } => {
            let passed = scenario.length >= *minimum;
            (
                passed,
                format!("Длина {} из {minimum} клеток.", scenario.length),
            )
        }
        CriterionRule::ReachCell { position } => {
            let passed = scenario.visited_cells.contains(position);
            (
                passed,
                format!(
                    "Клетка ({}, {}) {}; последняя позиция: ({}, {}).",
                    position.x,
                    position.y,
                    if passed {
                        "пройдена"
                    } else {
                        "не достигнута"
                    },
                    scenario.head.x,
                    scenario.head.y
                ),
            )
        }
        CriterionRule::StayAlive => (
            scenario.alive,
            if scenario.alive {
                "Змейка выжила."
            } else {
                "Змейка выбыла."
            }
            .to_owned(),
        ),
        CriterionRule::ValidExecution => {
            let passed = scenario.execution_error.is_none() && scenario.execution_calls > 0;
            (
                passed,
                if passed {
                    "Алгоритм исполнялся без runtime-ошибки."
                } else {
                    "Исполнение завершилось ошибкой."
                }
                .to_owned(),
            )
        }
        CriterionRule::WinMatch => {
            let passed = scenario
                .match_result
                .as_ref()
                .and_then(|result| result.winner)
                == Some(1);
            (
                passed,
                if passed {
                    "Алгоритм выиграл матч."
                } else {
                    "Алгоритм не стал победителем."
                }
                .to_owned(),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measured_scenario() -> ScenarioResult {
        ScenarioResult {
            scenario_id: "fixed-map".to_owned(),
            steps: 8,
            head: ScenarioPosition { x: 4, y: 3 },
            visited_cells: vec![
                ScenarioPosition { x: 1, y: 3 },
                ScenarioPosition { x: 4, y: 3 },
            ],
            alive: true,
            food_eaten: 2,
            score: 20,
            length: 6,
            execution_calls: 8,
            execution_error: None,
            match_result: Some(MatchResultData {
                reason: MatchEndReasonData::OneSurvivor,
                winner: Some(1),
            }),
        }
    }

    fn criterion(id: &str, rule: CriterionRule) -> CriterionSpec {
        CriterionSpec {
            id: id.to_owned(),
            description: format!("Check {id}"),
            scenario_id: "fixed-map".to_owned(),
            rule,
        }
    }

    #[test]
    fn every_typed_rule_uses_measured_game_results() {
        let criteria = vec![
            criterion("steps", CriterionRule::SurviveSteps { minimum: 8 }),
            criterion("food", CriterionRule::FoodEaten { minimum: 2 }),
            criterion("score", CriterionRule::ScoreAtLeast { minimum: 20 }),
            criterion("length", CriterionRule::LengthAtLeast { minimum: 6 }),
            criterion(
                "cell",
                CriterionRule::ReachCell {
                    position: ScenarioPosition { x: 4, y: 3 },
                },
            ),
            criterion("alive", CriterionRule::StayAlive),
            criterion("execution", CriterionRule::ValidExecution),
            criterion("winner", CriterionRule::WinMatch),
        ];

        let report = AssessmentReport::evaluate(&criteria, vec![measured_scenario()], Vec::new());
        assert!(report.passed);
        assert_eq!(report.criteria.len(), criteria.len());
        assert!(report.criteria.iter().all(|result| result.passed));
    }

    #[test]
    fn missing_scenario_and_runtime_errors_fail_criteria() {
        let scenario = ScenarioResult {
            execution_error: Some("fuel exhausted".to_owned()),
            match_result: None,
            ..measured_scenario()
        };
        let criteria = vec![
            criterion("runtime", CriterionRule::ValidExecution),
            criterion(
                "cell",
                CriterionRule::ReachCell {
                    position: ScenarioPosition { x: 0, y: 0 },
                },
            ),
            criterion("match", CriterionRule::WinMatch),
        ];
        let mut missing = criterion("missing", CriterionRule::StayAlive);
        missing.scenario_id = "missing-map".to_owned();
        let mut criteria = criteria;
        criteria.push(missing);
        let report = AssessmentReport::evaluate(&criteria, vec![scenario], Vec::new());
        assert!(!report.passed);
        assert!(report.criteria.iter().all(|result| !result.passed));
    }

    #[test]
    fn reach_cell_criterion_checks_the_whole_path_not_only_final_position() {
        let report = AssessmentReport::evaluate(
            &[criterion(
                "visited",
                CriterionRule::ReachCell {
                    position: ScenarioPosition { x: 1, y: 3 },
                },
            )],
            vec![measured_scenario()],
            Vec::new(),
        );
        assert!(report.passed);
    }
}
