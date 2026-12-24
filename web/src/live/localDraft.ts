// Несохранённые локальные правки привязаны к участнику и раунду; принятая версия хранится сервером.
export type LocalRoundDraft = { source: string; baseRevision: number };
export const roundDraftKey = (contest: string, participant: number, ordinal: number) =>
  ["arena-live-draft:v3", contest, participant, ordinal].join(":");
export function readRoundDraft(key: string | null): LocalRoundDraft | null {
  if (!key) return null;
  try {
    const text = localStorage.getItem(key);
    if (!text) return null;
    const value = JSON.parse(text);
    return typeof value.source === "string" && Number.isSafeInteger(value.baseRevision) && value.baseRevision >= 0
      ? value : null;
  } catch { return null; }
}
export function keepRoundDraft(key: string | null, draft: LocalRoundDraft | null) {
  if (!key) return;
  try {
    if (draft) localStorage.setItem(key, JSON.stringify(draft)); else localStorage.removeItem(key);
  } catch { /* Хранилище может быть недоступно; серверное автосохранение продолжает работать. */ }
}
export function draftRecovery(local: LocalRoundDraft | null, serverSource: string, revision: number) {
  if (!local || local.source === serverSource) return { initial: serverSource, dirty: false, conflict: null };
  return local.baseRevision === revision
    ? { initial: local.source, dirty: true, conflict: null }
    : { initial: serverSource, dirty: false, conflict: local };
}
