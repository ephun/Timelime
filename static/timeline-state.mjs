export const MIN_TIME = Date.parse('2003-04-18T19:47:00Z');

export function clampRange(from, to, now = Date.now()) {
  const max = Math.max(MIN_TIME + 1, now);
  let start = Number.isFinite(from) ? from : MIN_TIME;
  let end = Number.isFinite(to) ? to : max;
  if (end <= start) end = start + 1;
  const width = end - start;
  if (start < MIN_TIME) {
    start = MIN_TIME;
    end = Math.min(max, start + width);
  }
  if (end > max) {
    end = max;
    start = Math.max(MIN_TIME, end - width);
  }
  if (end <= MIN_TIME) return [MIN_TIME, MIN_TIME + 1];
  if (start >= max) return [max - 1, max];
  return [Math.max(MIN_TIME, start), Math.min(max, end)];
}

export function schedulePosition(startAt, endAt = startAt) {
  const start = new Date(startAt);
  const end = new Date(Math.max(startAt, endAt));
  const top = start.getHours() * 60 + start.getMinutes();
  const duration = Math.max(30, Math.round((end - start) / 60_000));
  return { top, height: Math.min(1_440 - top, duration) };
}

export function dayRange(center = Date.now(), now = Date.now()) {
  const date = new Date(center);
  const start = new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
  const end = new Date(date.getFullYear(), date.getMonth(), date.getDate() + 1).getTime();
  return clampRange(start, end, now);
}

export function weekRange(center = Date.now(), now = Date.now()) {
  const date = new Date(center);
  const start = new Date(date.getFullYear(), date.getMonth(), date.getDate() - date.getDay()).getTime();
  const end = new Date(start);
  end.setDate(end.getDate() + 7);
  return clampRange(start, end.getTime(), now);
}
