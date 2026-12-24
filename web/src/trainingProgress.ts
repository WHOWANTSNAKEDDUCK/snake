// Личный прогресс хранится отдельно от черновиков редактора.
export type TrainingProgress = { practices: string[]; quizzes: string[] };
export const trainingProgressKey = "arena-training-progress:v1";
const names = (value: unknown) => Array.isArray(value) ? [...new Set(value.filter((item): item is string => typeof item === "string"))] : [];
export function readTrainingProgress(): TrainingProgress {
  try {
    const raw = JSON.parse(localStorage.getItem(trainingProgressKey) ?? "{}");
    return { practices: names(raw.practices), quizzes: names(raw.quizzes) };
  } catch { return { practices: [], quizzes: [] }; }
}
export function writeTrainingProgress(progress: TrainingProgress) {
  try { localStorage.setItem(trainingProgressKey, JSON.stringify(progress)); }
  catch { /* Прогресс продолжает работать в открытой вкладке. */ }
}
export function markTrainingProgress(progress: TrainingProgress, kind: keyof TrainingProgress, id: string): TrainingProgress {
  return progress[kind].includes(id) ? progress : { ...progress, [kind]: [...progress[kind], id] };
}
export function quizPassed(answers: Record<number, number>, checks: readonly {correct:number}[]) {
  return checks.length > 0 && checks.every((check,i) => answers[i] === check.correct);
}
