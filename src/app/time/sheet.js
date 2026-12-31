// The behavior of the page for entering time: adding rows, recording, deleting, and taking either
// back. There is nothing to press for saving: a row is recorded when it is left. The server
// renders the page and decides what is valid.

const form = document.querySelector('#sheet');
const memberSelect = document.querySelector('#member');
const SCROLL_KEY = 'time-scroll';

/** How long to wait for an answer before treating it as lost. */
const TIMEOUT = 20_000;

/** Set once the page is on its way out with nothing left to record. */
let leaving = false;

let work = Promise.resolve();
let waiting = 0;

/** Sends changes one after another, so that each starts from what the one before recorded. */
function inTurn(task) {
  waiting += 1;
  work = work.then(task).finally(() => {
    waiting -= 1;
  });
  // A failure of one is no reason to skip the next.
  work = work.catch((error) => console.error(error));
}

/** Waits until all changes are through, including those added meanwhile. */
async function settled() {
  let last;
  while (last !== work) {
    last = work;
    await last;
  }
}

let release = () => {};
let released = Promise.resolve();

// Rows and the calendar must not move or be replaced between pressing something and letting go,
// or the click would get lost: pressing is also what leaves a row and has it recorded.
addEventListener(
  'pointerdown',
  () => {
    release();
    released = new Promise((resolve) => {
      release = resolve;
    });
    // In case letting go is never reported.
    setTimeout(release, 1000);
  },
  { capture: true },
);
for (const type of ['pointerup', 'pointercancel']) {
  // The click comes just after.
  addEventListener(type, () => setTimeout(release, 50), { capture: true });
}

// Rows

const rows = () => [...document.querySelectorAll('#rows tbody:not([data-deleted])')];
const field = (row, name) => row.querySelector(`[name="${name}"]`);
const fields = (row) => [field(row, 'time'), field(row, 'note')];
const rowButton = (row, value) => row.querySelector(`button[value="${value}"]`);
const labelOf = (row) => row.querySelector('[data-label]').textContent;

/**
 * What the page knows about a row besides its attributes, which hold the entry as last seen:
 * - tried: the input last sent or refused, to not send it again whenever the row is left
 * - key: the name of a new entry, which keeps the server from recording it twice
 * - pending: a request without an answer, so nobody knows whether it was carried out
 * - conflict: what someone else did to the entry, until the user decides
 * - before: the values that "元に戻す" brings back
 * - retry: what "もう一度" does
 */
const states = new WeakMap();
function stateOf(row) {
  if (!states.has(row)) states.set(row, {});
  return states.get(row);
}

/** Whether a row holds something that is not recorded, or may not be. */
const isDirty = (row) => fields(row).some((input) => input.value !== input.defaultValue);
const isUnrecorded = (row) => isDirty(row) || Boolean(stateOf(row).pending);

const inputOf = (row) => ({ time: field(row, 'time').value, note: field(row, 'note').value });
const isSame = (one, other) => one?.time === other.time && one?.note === other.note;

function newRow(project) {
  const row = document.querySelector('#new-row').content.cloneNode(true).firstElementChild;
  setProject(row, project);
  rowButton(row, 'remove').hidden = false;
  return row;
}

function addRow(project, after) {
  const row = newRow(project);
  if (after) after.after(row);
  else document.querySelector('#rows').append(row);
  field(row, 'time').focus();
}

function dropRow(row) {
  const all = rows();
  const next = all[all.indexOf(row) + 1] ?? all[all.indexOf(row) - 1];
  row.remove();
  showTotal();
  (next ? field(next, 'time') : document.querySelector('#add-row')).focus();
}

function setProject(row, { id, label }) {
  row.dataset.project = id;
  const text = row.querySelector('[data-label]');
  text.textContent = label;
  text.hidden = false;
  row.querySelector('[data-choose]')?.remove();
  rowButton(row, 'repeat').hidden = false;
}

/** The entry of a row as this page last saw it, or null for a new row. */
function seenEntry({ dataset }) {
  if (!dataset.entry) return null;
  return { id: Number(dataset.entry), minutes: Number(dataset.minutes), note: dataset.note };
}

function setSeen({ dataset }, { id, minutes, note }) {
  dataset.entry = id;
  dataset.minutes = minutes;
  dataset.note = note;
}

/** Shows an entry in its row, except where the user typed something since `input`. */
function accept(row, entry, input) {
  setSeen(row, entry);
  for (const name of ['time', 'note']) {
    const target = field(row, name);
    const value = target.value === input[name] ? entry[name] : target.value;
    target.defaultValue = entry[name];
    if (target.value !== value) target.value = value;
  }
  const by = row.querySelector('[data-entered-by]');
  by.hidden = !entry.entered_by;
  by.querySelector('span').textContent = entry.entered_by ?? '';
  rowButton(row, 'delete').hidden = false;
  rowButton(row, 'remove').hidden = true;
  Object.assign(stateOf(row), {
    tried: { time: entry.time, note: entry.note },
    key: null,
    pending: null,
    conflict: null,
  });
  clearProblem(row);
  showTotal();
  void refreshCalendar();
}

const formatMinutes = (minutes) =>
  `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, '0')}`;

/** Shows the total of what is recorded. */
function showTotal() {
  const total = rows().reduce((sum, { dataset }) => sum + Number(dataset.minutes ?? 0), 0);
  document.querySelector('#day-total').textContent = formatMinutes(total);
}

// Messages

/** Tells screen readers about a row, which the user may have left by then. */
function announce(row, message) {
  document.querySelector('#announcement').textContent = `${labelOf(row)} ${message}`;
}

function showStatus(row, status) {
  row.querySelector('[data-status]').textContent = status;
}

let nextId = 0;
const ensureId = (element) => (element.id ||= `sheet-${++nextId}`);

/** Shows what is wrong with a row, and the buttons that lead out of it. */
function showProblem(row, { message, field: name, ways = [] }) {
  clearProblem(row);
  const text = row.querySelector(`[data-error="${name === 'project' ? 'project' : 'time'}"]`);
  text.textContent = message;
  text.hidden = false;
  const more = row.querySelector('[data-error="time"]').closest('tr');
  more.hidden = name === 'project' && ways.length === 0;
  for (const button of more.querySelectorAll('button')) {
    button.hidden = !ways.includes(button.value);
  }
  const input =
    (name === 'project' && row.querySelector('[data-choose] input')) || field(row, 'time');
  if (name) input.setAttribute('aria-invalid', 'true');
  input.setAttribute('aria-describedby', ensureId(text));
  announce(row, message);
}

function clearProblem(row) {
  for (const text of row.querySelectorAll('[data-error]')) {
    text.textContent = '';
    (text.dataset.error === 'time' ? text.closest('tr') : text).hidden = true;
  }
  for (const input of row.querySelectorAll('input')) {
    input.removeAttribute('aria-invalid');
    if (input.name) input.removeAttribute('aria-describedby');
  }
}

/** Shows what someone else did to an entry, and lets the user decide. */
function showConflict(row, { message, conflict }, deleting) {
  stateOf(row).conflict = conflict;
  rowButton(row, 'revert').hidden = true;
  let ways = ['renew', 'drop'];
  if (conflict.current) ways = ['theirs', deleting ? 'delete-anyway' : 'overwrite'];
  showProblem(row, { message, ways });
}

// Requests

/**
 * Sends a change. Returns the server's answer, or a problem to show, with `lost` if nobody
 * knows whether the change was carried out. `doing` names it in the messages.
 */
async function send(url, body, doing) {
  let status;
  try {
    const response = await fetch(url, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({
        member: Number(form.dataset.member),
        day: form.dataset.day,
        ...body,
      }),
      signal: AbortSignal.timeout(TIMEOUT),
    });
    if (response.ok) return await response.json();
    status = response.status;
  } catch {
    const message = `サーバーから応答がなく、${doing}できたか分かりません。「もう一度」を押しても、二重にはなりません。`;
    return { problem: { message, lost: true, ways: ['retry'] } };
  }
  const message =
    status === 401
      ? `操作するユーザーが選ばれていないため、${doing}できませんでした。別のタブでユーザーを選んでから、もう一度操作してください。`
      : `${doing}できませんでした。時間をおいて、もう一度操作してください。`;
  return { problem: { message, lost: status >= 500, ways: ['retry'] } };
}

let refreshes = 0;

/** Replaces the calendar with what the server renders now, without losing the place in it. */
async function refreshCalendar() {
  refreshes += 1;
  const refresh = refreshes;
  let page;
  try {
    const response = await fetch(location.href);
    if (!response.ok) return;
    page = new DOMParser().parseFromString(await response.text(), 'text/html');
  } catch {
    // An old calendar is no reason to report a failure: the change is recorded.
    return;
  }
  await released;
  // A later one shows more.
  if (refresh !== refreshes) return;
  const old = document.querySelector('#calendar');
  const focused = old.contains(document.activeElement) && document.activeElement;
  const scrolled = document.querySelector('#calendar-scroll').scrollLeft;
  const calendar = page.querySelector('#calendar');
  old.replaceWith(calendar);
  document.querySelector('#calendar-scroll').scrollLeft = scrolled;
  if (focused) {
    [...calendar.querySelectorAll('a')]
      .find(({ textContent, href }) => href === focused.href && textContent === focused.textContent)
      ?.focus({ preventScroll: true });
  }
}

/** A name that no other entry has. Browsers offer `randomUUID` over HTTPS only. */
const randomKey = () =>
  [...crypto.getRandomValues(new Uint8Array(16))]
    .map((byte) => byte.toString(16).padStart(2, '0'))
    .join('');

/** Records a row as it is now. If `again`, also if that was tried before. */
function commit(row, again = false) {
  const state = stateOf(row);
  const input = inputOf(row);
  if (!again && (isSame(state.tried, input) || (!isDirty(row) && !state.tried))) return;
  state.tried = input;
  inTurn(() => record(row, input));
}

async function record(row, input) {
  const state = stateOf(row);
  if (!row.isConnected || state.conflict) return;
  const before = seenEntry(row);
  // First finds out what became of the last request.
  if (state.pending && !(await post(row, state.pending))) return;

  const isRecorded = fields(row).every(({ name, defaultValue }) => input[name] === defaultValue);
  if (isRecorded) {
    clearProblem(row);
    if (!before) showStatus(row, '');
  } else if (!row.dataset.entry && !input.time.trim()) {
    // Not a mistake: the user may be on the way to the time.
    clearProblem(row);
    showStatus(row, '時間を入れると記録されます');
    announce(row, '時間を入れると記録されます。');
    return;
  } else {
    const entry = seenEntry(row);
    const request = {
      input,
      row: {
        entry,
        key: entry ? null : (state.key ??= randomKey()),
        project_id: row.dataset.project ? Number(row.dataset.project) : null,
        ...input,
      },
    };
    if (!(await post(row, request))) return;
  }

  const after = seenEntry(row);
  if (before && (before.minutes !== after.minutes || before.note !== after.note)) {
    state.before = before;
    rowButton(row, 'revert').hidden = false;
  }
}

/** Sends a row, shows the outcome in it, and returns whether it was recorded. */
async function post(row, request) {
  const state = stateOf(row);
  showStatus(row, '記録中');
  const { entry, problem } = await send(form.dataset.save, { row: request.row }, '記録');
  await released;
  if (entry) {
    accept(row, entry, request.input);
    showStatus(row, '記録しました');
    announce(row, 'を記録しました。');
    return true;
  }
  showStatus(row, '記録できていません');
  state.pending = problem.lost ? request : null;
  if (state.pending && !row.dataset.entry) rowButton(row, 'remove').hidden = true;
  if (problem.conflict) {
    showConflict(row, problem);
    return false;
  }
  state.retry = () => commit(row, true);
  let ways = problem.ways ?? [];
  if (!problem.field && !problem.ways) ways = ['retry'];
  if (row.dataset.entry && !problem.lost) ways = [...ways, 'reset'];
  showProblem(row, { ...problem, ways });
  return false;
}

/** Records the values from before the last change again. */
function revert(row) {
  const state = stateOf(row);
  field(row, 'time').value = formatMinutes(state.before.minutes);
  field(row, 'note').value = state.before.note;
  field(row, 'time').focus();
  commit(row, true);
  inTurn(() => {
    if (isUnrecorded(row)) return;
    rowButton(row, 'revert').hidden = true;
    showStatus(row, '元に戻しました');
    announce(row, 'を元に戻しました。');
  });
}

/** Deletes the entry of a row at once, and offers to restore it in the same place. */
async function remove(row) {
  const state = stateOf(row);
  if (!row.isConnected) return;
  if (state.pending && !(await post(row, state.pending))) return;
  const entry = seenEntry(row);
  if (!entry) return;
  const { problem } = await send(form.dataset.delete, { entry }, '削除');
  await released;
  if (problem?.conflict) {
    showConflict(row, problem, true);
    return;
  }
  if (problem) {
    state.retry = () => inTurn(() => remove(row));
    showProblem(row, { ...problem, ways: ['retry'] });
    return;
  }

  const offer = document.querySelector('#deleted-row').content.cloneNode(true).firstElementChild;
  const text = `${labelOf(row)} ${formatMinutes(entry.minutes)}${entry.note && `「${entry.note}」`}`;
  Object.assign(offer.dataset, {
    project: row.dataset.project,
    label: labelOf(row),
    minutes: entry.minutes,
    note: entry.note,
    key: randomKey(),
  });
  offer.querySelector('[data-text]').textContent = `${text} を削除しました。`;
  const isElsewhere = document.activeElement !== document.body && !row.contains(document.activeElement);
  announce(row, 'を削除しました。「元に戻す」で戻せます。');
  row.replaceWith(offer);
  if (!isElsewhere) offer.querySelector('button').focus();
  showTotal();
  void refreshCalendar();
}

/** Records a deleted entry again. */
async function restore(offer) {
  if (!offer.isConnected) return;
  const { project, label, minutes, note, key } = offer.dataset;
  const error = offer.querySelector('[data-error]');
  error.hidden = true;
  const { entry, problem } = await send(
    form.dataset.save,
    {
      row: {
        entry: null,
        key,
        project_id: Number(project),
        time: formatMinutes(Number(minutes)),
        note,
      },
    },
    '復元',
  );
  await released;
  if (problem) {
    error.textContent = problem.message.replace('「もう一度」', '「元に戻す」');
    error.hidden = false;
    document.querySelector('#announcement').textContent = error.textContent;
    return;
  }
  const row = newRow({ id: project, label });
  const hadFocus = offer.contains(document.activeElement);
  offer.replaceWith(row);
  accept(row, entry, inputOf(row));
  showStatus(row, '元に戻しました');
  announce(row, 'を元に戻しました。');
  if (hadFocus) field(row, 'time').focus();
}

/** The ways out of a problem, by the value of their buttons. */
const resolutions = {
  retry: (row) => stateOf(row).retry(),
  reset(row) {
    for (const input of fields(row)) input.value = input.defaultValue;
    stateOf(row).tried = inputOf(row);
    clearProblem(row);
    showStatus(row, '');
  },
  theirs(row) {
    accept(row, stateOf(row).conflict.current, inputOf(row));
    showStatus(row, '相手の値にしました');
  },
  overwrite(row) {
    setSeen(row, stateOf(row).conflict.current);
    stateOf(row).conflict = null;
    commit(row, true);
  },
  renew(row) {
    delete row.dataset.entry;
    delete row.dataset.minutes;
    delete row.dataset.note;
    // Compared to nothing recorded, everything is new.
    for (const input of fields(row)) {
      const { value } = input;
      input.defaultValue = '';
      input.value = value;
    }
    rowButton(row, 'delete').hidden = true;
    stateOf(row).conflict = null;
    commit(row, true);
  },
  drop: dropRow,
  'delete-anyway'(row) {
    setSeen(row, stateOf(row).conflict.current);
    stateOf(row).conflict = null;
    inTurn(() => remove(row));
  },
};

// Leaving

/** Asks whether to leave without recording. Closing the dialog in any other way means no. */
function confirmLoss() {
  const dialog = document.querySelector('#leave');
  dialog.returnValue = 'stay';
  dialog.showModal();
  return new Promise((resolve) => {
    dialog.addEventListener('close', () => resolve(dialog.returnValue === 'leave'), { once: true });
  });
}

document.querySelector('#leave')?.addEventListener('click', ({ target, currentTarget }) => {
  const button = target.closest('button');
  if (button) currentTarget.close(button.value);
});

let destination;

/** Goes to another page once everything is recorded, or asks if something cannot be. */
async function leave(url) {
  // The last choice counts if there are several while waiting.
  const isWaiting = destination !== undefined;
  destination = url;
  if (isWaiting) return;
  if (form) {
    for (const row of rows()) if (isDirty(row)) commit(row);
    await settled();
    const unrecorded = rows().find(isUnrecorded);
    if (unrecorded && !(await confirmLoss())) {
      destination = undefined;
      // The field names the member whose time is still shown.
      if (memberSelect) {
        const shown = [...memberSelect.options].find((option) => option.defaultSelected);
        memberSelect.value = shown.value;
      }
      field(unrecorded, 'time').focus();
      return;
    }
  }
  const target = new URL(destination, location.href);
  destination = undefined;
  leaving = true;
  if (target.pathname === location.pathname) sessionStorage.setItem(SCROLL_KEY, String(scrollY));
  location.href = target.href;
}

document.addEventListener('click', (event) => {
  if (event.defaultPrevented || event.button !== 0) return;
  if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
  // A cell of the calendar leads where the date above it does.
  const day = event.target.closest('#calendar td[data-day]')?.dataset.day;
  const link = day
    ? document.querySelector(`#calendar a[data-day="${day}"]`)
    : event.target.closest('a[href]');
  if (!link || link.target || link.hash) return;
  event.preventDefault();
  void leave(link.href);
});

memberSelect?.addEventListener('change', () => {
  const query = new URLSearchParams(new FormData(memberSelect.form));
  void leave(`?${query}`);
});

// Closing and reloading leave no time to record, so the browser's own warning has to do.
addEventListener('beforeunload', (event) => {
  if (!leaving && form && (waiting > 0 || rows().some(isUnrecorded))) event.preventDefault();
});

// The browser's back button can bring back the page as it was before other changes.
addEventListener('pageshow', ({ persisted }) => {
  if (!persisted) return;
  leaving = true;
  location.reload();
});

// Finding a project

const projects = form
  ? JSON.parse(form.dataset.projects).map(({ id, product, name }) => ({
      id: String(id),
      label: `${id} ${product} / ${name}`,
      text: normalize(`${product} / ${name}`),
    }))
  : [];

/** Makes full-width and half-width characters, and upper and lower case, the same. */
function normalize(text) {
  return text.normalize('NFKC').toLowerCase().trim();
}

/** Returns the projects for a search, with the one that has exactly this number first. */
function matches(search) {
  const words = search.split(/\s+/);
  const exact = projects.filter(({ id }) => id === search);
  const named = projects.filter(
    ({ id, text }) => id !== search && words.every((word) => text.includes(word)),
  );
  return { exact, all: [...exact, ...named] };
}

function openList(input) {
  const search = normalize(input.value);
  const { exact, all } = matches(search);
  const [list, status] = listOf(input);
  const template = document.querySelector('#project-option').content.firstElementChild;
  list.replaceChildren(
    ...all.map(({ id, label }) => {
      const option = template.cloneNode(true);
      option.dataset.id = id;
      option.textContent = label;
      ensureId(option);
      return option;
    }),
  );
  list.hidden = all.length === 0;
  input.setAttribute('aria-expanded', String(all.length > 0));
  input.setAttribute('aria-controls', ensureId(list));
  status.textContent =
    all.length > 0 ? `候補が${all.length}件あります。` : '該当するプロジェクトがありません。';
  // The list itself shows how many there are.
  status.classList.toggle('sr-only', all.length > 0);
  activate(input, exact.length > 0 ? list.firstElementChild : null);
}

function closeList(input) {
  const [list, status] = listOf(input);
  list.hidden = true;
  list.replaceChildren();
  input.setAttribute('aria-expanded', 'false');
  input.removeAttribute('aria-activedescendant');
  if (status.classList.contains('sr-only') || !input.value) status.textContent = '';
}

function listOf(input) {
  const search = input.closest('[data-search]');
  return [search.querySelector('[role="listbox"]'), search.querySelector('[role="status"]')];
}

const activeOption = (input) => listOf(input)[0].querySelector('[aria-selected="true"]');

function activate(input, option) {
  activeOption(input)?.removeAttribute('aria-selected');
  if (option) {
    option.setAttribute('aria-selected', 'true');
    option.scrollIntoView({ block: 'nearest' });
    input.setAttribute('aria-activedescendant', option.id);
  } else {
    input.removeAttribute('aria-activedescendant');
  }
}

function choose(input, option) {
  const project = projects.find(({ id }) => id === option.dataset.id);
  const row = input.closest('tbody');
  input.value = '';
  closeList(input);
  if (row) {
    clearProblem(row);
    setProject(row, project);
    field(row, 'time').focus();
  } else {
    addRow(project);
  }
}

function searchKey(event) {
  const input = event.target;
  const [list] = listOf(input);
  if (event.key === 'Enter') {
    // Never saves the table: the search is not a part of it.
    event.preventDefault();
    const option = activeOption(input);
    if (option) choose(input, option);
    else if (input.value.trim()) openList(input);
  } else if (event.key === 'Escape' && !list.hidden) {
    event.preventDefault();
    closeList(input);
  } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
    event.preventDefault();
    if (list.hidden) openList(input);
    const options = [...list.children];
    if (options.length === 0) return;
    const active = options.indexOf(activeOption(input));
    const step = event.key === 'ArrowDown' ? 1 : -1;
    const next = active < 0 && step < 0 ? options.length - 1 : active + step;
    activate(input, options[(next + options.length) % options.length]);
  }
}

/** Moves from a note to the next row, past the buttons of this one. */
function noteTab(event) {
  const all = rows();
  const next = all[all.indexOf(event.target.closest('tbody')) + 1];
  const input = next
    ? (next.querySelector('[data-choose] input') ?? field(next, 'time'))
    : document.querySelector('#add-row');
  event.preventDefault();
  input.focus();
  input.select();
}

const isSearch = (element) => element.matches('[role="combobox"]');

form?.addEventListener('submit', (event) => event.preventDefault());

form?.addEventListener('input', ({ target }) => {
  if (!isSearch(target)) {
    const row = target.closest('tbody');
    if (!stateOf(row).pending && !stateOf(row).conflict) showStatus(row, '');
  } else if (target.value.trim()) {
    openList(target);
  } else {
    closeList(target);
  }
});

form?.addEventListener('keydown', (event) => {
  // Enter and the arrows belong to the input method while it converts.
  if (event.isComposing) return;
  if (isSearch(event.target)) searchKey(event);
  else if (event.key === 'Enter' && event.target.matches('input')) {
    event.preventDefault();
    commit(event.target.closest('tbody'));
  } else if (event.key === 'Tab' && !event.shiftKey && event.target.name === 'note') noteTab(event);
});

form?.addEventListener('focusout', ({ target, relatedTarget }) => {
  if (isSearch(target)) closeList(target);
  const row = target.closest('#rows tbody:not([data-deleted])');
  // Going to another window leaves the input where it is.
  if (row && !row.contains(relatedTarget) && document.hasFocus()) commit(row);
});

// Keeps the focus in the search while an option is pressed.
form?.addEventListener('pointerdown', (event) => {
  if (event.target.closest('[role="option"]')) event.preventDefault();
});
form?.addEventListener('mousedown', (event) => {
  if (event.target.closest('[role="listbox"]')) event.preventDefault();
});

form?.addEventListener('click', ({ target }) => {
  const option = target.closest('[role="option"]');
  if (option) {
    choose(option.closest('[data-search]').querySelector('input'), option);
    return;
  }
  if (isSearch(target) && listOf(target)[0].hidden) openList(target);

  const row = target.closest('tbody');
  const action = row && target.closest('button')?.value;
  if (action === 'repeat') {
    addRow({ id: row.dataset.project, label: labelOf(row) }, row);
  } else if (action === 'delete') {
    inTurn(() => remove(row));
  } else if (action === 'undo') {
    inTurn(() => restore(row));
  } else if (action === 'revert') {
    revert(row);
  } else if (action === 'remove') {
    // It may be on its way to the server.
    inTurn(() => {
      if (row.isConnected && !row.dataset.entry && !stateOf(row).pending) dropRow(row);
    });
  } else if (action) {
    resolutions[action](row);
    // The pressed button is gone.
    if (row.isConnected) field(row, 'time').focus();
  }
});

// Arriving

const selected = document.querySelector('#calendar [aria-current="date"]');
const calendar = document.querySelector('#calendar-scroll');
if (selected && calendar.scrollWidth > calendar.clientWidth) {
  const { left, width } = selected.getBoundingClientRect();
  const box = calendar.getBoundingClientRect();
  calendar.scrollLeft += left + width / 2 - (box.left + box.width / 2);
}

const scrolled = sessionStorage.getItem(SCROLL_KEY);
sessionStorage.removeItem(SCROLL_KEY);
if (scrolled !== null) {
  scrollTo(0, Number(scrolled));
  // The next Tab leads to the first row, as after choosing a day by hand.
  document.querySelector('#day-heading').focus({ preventScroll: true });
}
