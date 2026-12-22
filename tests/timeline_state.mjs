import assert from 'node:assert/strict';
import { MIN_TIME, clampRange, dayRange, weekRange, schedulePosition } from '../static/timeline-state.mjs';

const now = Date.parse('2026-12-22T05:00:00Z');
assert.equal(MIN_TIME, Date.parse('2003-04-18T19:47:00Z'));
const before = clampRange(MIN_TIME - 10_000, MIN_TIME - 1, now);
assert.equal(before[0], MIN_TIME);
assert.ok(before[1] > before[0] && before[1] <= now);
const after = clampRange(now + 1, now + 10_000, now);
assert.equal(after[1], now);
assert.ok(after[0] >= MIN_TIME && after[0] < after[1]);
assert.deepEqual(clampRange(MIN_TIME - 1, now + 1, now), [MIN_TIME, now]);

const day = dayRange(Date.parse('2026-12-20T18:00:00Z'), now);
assert.equal(day[1] - day[0], 86_400_000);
const currentDay = dayRange(now, now);
assert.equal(currentDay[1], now);

const week = weekRange(Date.parse('2026-12-16T18:00:00Z'), now);
assert.equal(week[1] - week[0], 7 * 86_400_000);
assert.equal(new Date(week[0]).getDay(), 0);
const scheduleStart = new Date(2026, 11, 20, 6, 0).getTime();
const scheduleEnd = new Date(2026, 11, 20, 7, 30).getTime();
const position = schedulePosition(scheduleStart, scheduleEnd);
assert.deepEqual(position, { top: 360, height: 90 });
console.log('timeline state tests passed');
