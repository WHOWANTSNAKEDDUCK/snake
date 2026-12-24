// Return the last chapter whose top has crossed the reading line.
export function chapterAt<T extends string>(chapters: readonly {id:T;top:number}[], readingLine: number, atBottom: boolean): T | undefined {
  if (atBottom) return chapters.at(-1)?.id;
  let active=chapters[0]?.id;
  for (const chapter of chapters) if (chapter.top <= readingLine) active=chapter.id;
  return active;
}
