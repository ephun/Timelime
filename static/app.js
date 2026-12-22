import { MIN_TIME, clampRange, dayRange, weekRange, schedulePosition } from './timeline-state.mjs';

const $ = selector => document.querySelector(selector);
const NS = 'http://www.w3.org/2000/svg';
const initial = clampRange(Date.now() - 30 * 86_400_000, Date.now());
const state = { from: initial[0], to: initial[1], drag: null, mode: 'range' };

const api = async (path, options = {}) => {
  const response = await fetch(path, {
    ...options,
    headers: { 'content-type': 'application/json', ...(options.headers || {}) },
  });
  if (!response.ok) {
    let value = {};
    try { value = await response.json(); } catch {}
    throw Error(value.error || response.statusText);
  }
  return response.status === 204 ? null : response.json();
};

const showAuth = setup => {
  $('#app').hidden = true;
  $('#auth').hidden = false;
  $('#auth-submit').textContent = setup ? 'Create owner' : 'Sign in';
  $('#auth-form').dataset.setup = setup;
};

async function boot() {
  const status = await api('/api/status');
  try {
    await api('/api/me');
    $('#auth').hidden = true;
    $('#app').hidden = false;
    load();
  } catch {
    showAuth(status.needs_setup);
  }
}

$('#auth-form').addEventListener('submit', async event => {
  event.preventDefault();
  const setup = event.currentTarget.dataset.setup === 'true';
  const body = JSON.stringify({ username: $('#username').value, password: $('#password').value });
  try {
    await api(setup ? '/api/setup' : '/api/login', { method: 'POST', body });
    if (setup) await api('/api/login', { method: 'POST', body });
    location.reload();
  } catch (error) {
    $('#auth-error').textContent = error.message;
  }
});

const svg = (name, attrs = {}) => {
  const node = document.createElementNS(NS, name);
  for (const [key, value] of Object.entries(attrs)) node.setAttribute(key, value);
  return node;
};
const formatDate = value => new Intl.DateTimeFormat(undefined, { year: 'numeric', month: 'short', day: 'numeric' }).format(value);
const formatTime = value => new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit' }).format(value);
const escapeText = value => String(value);

function setRange(from, to, mode = 'range') {
  [state.from, state.to] = clampRange(from, to);
  state.mode = mode;
  const calendarMode = mode === 'day' || mode === 'week';
  const schedule = $('#schedule');
  $('#timeline').hidden = calendarMode;
  schedule.hidden = !calendarMode;
  $('#zoom-in').hidden = calendarMode;
  $('#zoom-out').hidden = calendarMode;
  $('#calendar-prev').hidden = !calendarMode;
  $('#calendar-next').hidden = !calendarMode;
  $('#view-day').classList.toggle('active', mode === 'day');
  $('#view-week').classList.toggle('active', mode === 'week');
}

function rangeLabel() {
  const start = formatDate(state.from);
  const end = formatDate(state.to);
  $('#range').textContent = state.mode === 'day'
    ? `${start} · ${formatTime(state.from)}–${formatTime(state.to)}`
    : start === end ? start : `${start} — ${end}`;
}

function ticks(span) {
  const options = [3_600_000, 21_600_000, 86_400_000, 604_800_000, 2_592_000_000, 31_536_000_000];
  return options.find(value => span / value < 12) || options.at(-1);
}

async function load() {
  setRange(state.from, state.to, state.mode);
  rangeLabel();
  const calendarMode = state.mode === 'day' || state.mode === 'week';
  const host = calendarMode ? $('#schedule') : $('#timeline');
  const width = Math.max(320, host.clientWidth);
  const height = host.clientHeight;
  try {
    const queryPixels = calendarMode ? 10000 : width;
    const page = await api(`/api/timeline?from_ms=${Math.round(state.from)}&to_ms=${Math.round(state.to)}&pixels=${queryPixels}`);
    if (calendarMode) renderSchedule(page);
    else render(page, width, height);
  } catch (error) {
    if (error.message.includes('authentication')) location.reload();
  }
}

function renderSchedule(page) {
  const schedule = $('#schedule');
  const head = $('#schedule-head');
  const grid = $('#schedule-grid');
  const days = state.mode === 'day' ? 1 : 7;
  schedule.style.setProperty('--days', days);
  head.replaceChildren();
  grid.replaceChildren();

  head.append(document.createElement('span'));
  const dayStarts = [];
  const rangeStart = new Date(state.from);
  for (let index = 0; index < days; index += 1) {
    const start = new Date(rangeStart.getFullYear(), rangeStart.getMonth(), rangeStart.getDate() + index);
    dayStarts.push(start.getTime());
    const label = document.createElement('div');
    label.className = 'day';
    if (new Date().toDateString() === start.toDateString()) label.classList.add('today');
    label.textContent = new Intl.DateTimeFormat(undefined, { weekday: 'short', month: 'short', day: 'numeric' }).format(start);
    head.append(label);
  }

  const times = document.createElement('div');
  times.className = 'schedule-times';
  for (let hour = 0; hour < 24; hour += 1) {
    const label = document.createElement('time');
    label.className = 'schedule-time';
    label.style.top = `${hour * 60}px`;
    label.textContent = new Intl.DateTimeFormat(undefined, { hour: 'numeric' }).format(new Date(2000, 0, 1, hour));
    times.append(label);
  }
  grid.append(times);

  const columns = dayStarts.map(start => {
    const column = document.createElement('div');
    column.className = 'schedule-day';
    column.dataset.start = start;
    grid.append(column);
    return column;
  });

  for (const item of page.items) {
    const date = new Date(item.start_ms);
    const dayStart = new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
    const dayIndex = dayStarts.indexOf(dayStart);
    if (dayIndex < 0) continue;
    const position = schedulePosition(item.start_ms, item.end_ms ?? item.start_ms);
    const card = document.createElement('div');
    card.className = 'schedule-event';
    card.tabIndex = 0;
    card.role = 'link';
    card.style.top = `${position.top}px`;
    card.style.height = `${position.height}px`;
    card.style.setProperty('--event-color', item.color || '#a78bfa');
    const title = document.createElement('b');
    title.textContent = item.type === 'bucket' ? `${item.count} events` : item.title;
    const time = document.createElement('time');
    time.textContent = formatTime(item.start_ms);
    card.append(title, time);
    if (item.type === 'bucket') card.addEventListener('click', () => { setRange(...dayRange(item.start_ms), 'day'); load(); });
    else card.addEventListener('click', () => window.open(item.url, '_blank', 'noopener'));
    card.addEventListener('keydown', event => { if (event.key === 'Enter') card.click(); });
    columns[dayIndex].append(card);
  }

  const now = new Date();
  const todayStart = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const todayIndex = dayStarts.indexOf(todayStart);
  if (todayIndex >= 0) {
    const line = document.createElement('div');
    line.className = 'schedule-now';
    line.style.top = `${now.getHours() * 60 + now.getMinutes()}px`;
    columns[todayIndex].append(line);
  }
  const scroll = schedule.querySelector('.schedule-scroll');
  if (!scroll.dataset.positioned) {
    scroll.scrollTop = 7 * 60;
    scroll.dataset.positioned = 'true';
  }
}

function render(page, width, height) {
  const chart = $('#chart');
  chart.replaceChildren();
  chart.setAttribute('viewBox', `0 0 ${width} ${height}`);
  const top = 38;
  const laneHeight = 96;
  const span = state.to - state.from;
  const x = time => (time - state.from) / span * width;
  const sources = [...new Set(page.items.map(item => item.source || 'events'))];
  const laneIndex = new Map(sources.map((source, index) => [source, index]));
  const step = ticks(span);

  for (let time = Math.ceil(state.from / step) * step; time < state.to; time += step) {
    const position = x(time);
    chart.append(svg('line', { x1: position, y1: 0, x2: position, y2: height, class: 'grid' }));
    const label = svg('text', { x: position + 5, y: 19, class: 'axis' });
    label.textContent = span <= 7 * 86_400_000 ? `${formatDate(time)} ${formatTime(time)}` : formatDate(time);
    chart.append(label);
  }

  sources.forEach((source, index) => {
    const y = top + index * laneHeight;
    chart.append(svg('rect', { x: 0, y, width, height: laneHeight - 2, class: 'lane' }));
    const label = svg('text', { x: 9, y: y + 16, class: 'lane-label' });
    label.textContent = source;
    chart.append(label);
  });

  const now = x(Date.now());
  if (now >= 0 && now <= width) chart.append(svg('line', { x1: now, y1: 0, x2: now, y2: height, class: 'now' }));

  page.items.forEach(item => {
    const y = top + (laneIndex.get(item.source) || 0) * laneHeight + 25;
    if (item.type === 'bucket') {
      const bucketWidth = Math.max(6, x(item.end_ms) - x(item.start_ms));
      const group = svg('g', { class: 'bucket', transform: `translate(${x(item.start_ms)} ${y})` });
      group.append(svg('rect', { width: bucketWidth, height: 54, rx: 7, fill: item.color, opacity: .82 }));
      const text = svg('text', { x: 7, y: 31 });
      text.textContent = item.count;
      group.append(text);
      group.addEventListener('click', () => zoomAt(item.start_ms, .35));
      chart.append(group);
      return;
    }

    const end = item.end_ms ?? item.start_ms + span / 80;
    const immich = item.source === 'immich';
    const eventWidth = Math.max(immich ? 190 : 124, Math.min(width, x(end) - x(item.start_ms)));
    const group = svg('g', { class: 'event', transform: `translate(${x(item.start_ms)} ${y})`, tabindex: 0, role: 'link' });
    group.append(svg('rect', { width: eventWidth, height: 56, rx: 7, fill: `${item.color}33`, stroke: item.color }));
    if (immich) {
      group.append(svg('image', { x: 4, y: 4, width: 64, height: 48, href: `/api/thumbnail/${item.external_id}`, class: 'thumb', preserveAspectRatio: 'xMidYMid slice' }));
    }
    const text = svg('text', { x: immich ? 76 : 9, y: 24 });
    text.textContent = escapeText(item.title).slice(0, Math.max(1, Math.floor((eventWidth - (immich ? 80 : 14)) / 7)));
    group.append(text);
    const meta = svg('text', { x: immich ? 76 : 9, y: 43, class: 'meta' });
    meta.textContent = formatTime(item.start_ms);
    group.append(meta);
    group.addEventListener('click', () => window.open(item.url, '_blank', 'noopener'));
    group.addEventListener('keydown', event => { if (event.key === 'Enter') group.dispatchEvent(new Event('click')); });
    chart.append(group);
  });

  $('#empty').hidden = page.total !== 0;
  $('#density').textContent = page.lod ? `${page.total.toLocaleString()} · LOD ${duration(page.bucket_ms)}` : `${page.total.toLocaleString()} events`;
}

function duration(milliseconds) {
  const units = [[31_536_000_000, 'y'], [2_592_000_000, 'mo'], [604_800_000, 'w'], [86_400_000, 'd'], [3_600_000, 'h'], [60_000, 'm'], [1_000, 's']];
  const unit = units.find(([size]) => milliseconds >= size) || [1, 'ms'];
  return `${Math.round(milliseconds / unit[0])}${unit[1]}`;
}

function zoomAt(center, factor) {
  const span = (state.to - state.from) * factor;
  setRange(center - span / 2, center + span / 2);
  load();
}

$('#zoom-in').onclick = () => zoomAt((state.from + state.to) / 2, .5);
$('#zoom-out').onclick = () => zoomAt((state.from + state.to) / 2, 2);
$('#today').onclick = () => { setRange(...dayRange(Date.now()), 'day'); load(); };
$('#view-day').onclick = () => { setRange(...dayRange((state.from + state.to) / 2), 'day'); load(); };
$('#view-week').onclick = () => { setRange(...weekRange((state.from + state.to) / 2), 'week'); load(); };
function moveCalendar(direction) {
  const days = state.mode === 'week' ? 7 : 1;
  const start = new Date(state.from);
  start.setDate(start.getDate() + direction * days);
  const range = state.mode === 'week' ? weekRange(start.getTime()) : dayRange(start.getTime());
  setRange(...range, state.mode);
  load();
}
$('#calendar-prev').onclick = () => moveCalendar(-1);
$('#calendar-next').onclick = () => moveCalendar(1);

const host = $('#timeline');
host.addEventListener('wheel', event => {
  event.preventDefault();
  const center = state.from + event.offsetX / host.clientWidth * (state.to - state.from);
  zoomAt(center, event.deltaY > 0 ? 1.25 : .8);
}, { passive: false });
host.addEventListener('pointerdown', event => {
  state.drag = { x: event.clientX, from: state.from, to: state.to };
  host.setPointerCapture(event.pointerId);
});
host.addEventListener('pointermove', event => {
  if (!state.drag) return;
  const delta = (event.clientX - state.drag.x) / host.clientWidth * (state.drag.to - state.drag.from);
  setRange(state.drag.from - delta, state.drag.to - delta);
  rangeLabel();
});
host.addEventListener('pointerup', () => { if (state.drag) { state.drag = null; load(); } });
host.addEventListener('keydown', event => {
  if (event.key === '+' || event.key === '=') $('#zoom-in').click();
  if (event.key === '-') $('#zoom-out').click();
  const step = (state.to - state.from) * .1;
  if (event.key === 'ArrowLeft') { setRange(state.from - step, state.to - step); load(); }
  if (event.key === 'ArrowRight') { setRange(state.from + step, state.to + step); load(); }
  if (event.key === 'Home') { setRange(MIN_TIME, Math.min(Date.now(), MIN_TIME + (state.to - state.from))); load(); }
  if (event.key === 'End') { setRange(Date.now() - (state.to - state.from), Date.now()); load(); }
});
window.addEventListener('resize', () => { clearTimeout(window.resizeTimer); window.resizeTimer = setTimeout(load, 120); });

async function loadConnections() {
  const connections = await api('/api/settings/connections');
  for (const connection of connections) {
    const form = document.querySelector(`[data-connection="${connection.kind}"]`);
    if (!form) continue;
    form.elements.api_url.value = connection.api_url;
    form.elements.public_url.value = connection.public_url;
    form.elements.enabled.checked = connection.enabled;
    const key = form.elements.api_key;
    if (key) key.placeholder = connection.has_secret ? 'Configured' : 'API key';
    if (connection.enabled) testConnection(form);
    else setConnectionStatus(form, false, 'Disabled', true);
  }
}

function setConnectionStatus(form, ok, detail, neutral = false) {
  const status = form.querySelector('.connection-status');
  status.textContent = detail;
  status.classList.toggle('ok', ok && !neutral);
  status.classList.toggle('bad', !ok && !neutral);
}

async function testConnection(form) {
  setConnectionStatus(form, false, 'Testing', true);
  try {
    const result = await api(`/api/settings/connections/${form.dataset.connection}/test`, { method: 'POST' });
    setConnectionStatus(form, result.ok, result.detail);
  } catch (error) {
    setConnectionStatus(form, false, error.message);
  }
}

$('#settings-button').onclick = async () => {
  $('#app').hidden = true;
  $('#settings').hidden = false;
  await loadConnections();
};
$('#settings-back').onclick = () => {
  $('#settings').hidden = true;
  $('#app').hidden = false;
};
for (const form of document.querySelectorAll('.connection-card')) {
  form.addEventListener('submit', async event => {
    event.preventDefault();
    const key = form.elements.api_key;
    const payload = {
      enabled: form.elements.enabled.checked,
      api_url: form.elements.api_url.value,
      public_url: form.elements.public_url.value,
      api_key: key?.value || null,
    };
    try {
      await api(`/api/settings/connections/${form.dataset.connection}`, {
        method: 'PUT', body: JSON.stringify(payload),
      });
      if (key) key.value = '';
      await testConnection(form);
    } catch (error) {
      setConnectionStatus(form, false, error.message);
    }
  });
  form.querySelector('.test-connection').onclick = () => testConnection(form);
}

$('#logout').onclick = async () => { await api('/api/logout', { method: 'POST' }); location.reload(); };
$('#key').onclick = () => $('#key-dialog').showModal();
$('#create-key').onclick = async () => {
  try {
    const key = await api('/api/keys', { method: 'POST', body: JSON.stringify({ name: $('#key-name').value }) });
    $('#key-value').hidden = false;
    $('#key-value').textContent = key.secret;
  } catch (error) {
    $('#key-value').hidden = false;
    $('#key-value').textContent = error.message;
  }
};

boot();
