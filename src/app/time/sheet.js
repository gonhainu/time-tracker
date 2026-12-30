// The behavior of the page for entering time: adding rows, saving, deleting, and taking either
// back. It asks little: choosing another day or person saves the changes, and a deleted entry can
// be restored. Only leaving for another page with unsaved changes asks whether to lose them.
// The server renders every row and decides what is valid.

const form = document.querySelector('#sheet');
const memberSelect = document.querySelector('#member');
const saveButton = form?.querySelector('[type="submit"]');
const SCROLL_KEY = 'time-scroll';
const SAVED_KEY = 'time-saved';

/** Set once the page is on its way out with nothing left to save. */
let leaving = false;

let work = Promise.resolve();

/** Runs changes one after another, so that none starts from rows that another one replaces. */
function inTurn(task) {
  const result = work.then(task);
  work = result.catch(() => {});
  return result;
}

// Rows

const rows = () => [...document.querySelectorAll('#rows tbody:not([data-deleted])')];
const field = (row, name) => row.querySelector(`[name="${name}"]`);
const fields = (row) => [field(row, 'time'), field(row, 'note')];
const rowButton = (row, value) => row.querySelector(`button[value="${value}"]`);

/** Whether a row holds something that is not saved. */
const isDirty = (row) => fields(row).some((input) => input.value !== input.defaultValue);
const isAnyDirty = () => rows().some(isDirty);

function addRow(project, after) {
  const row = document.querySelector('#new-row').content.cloneNode(true).firstElementChild;
  setProject(row, project);
  rowButton(row, 'remove').hidden = false;
  if (after) after.after(row);
  else document.querySelector('#rows').append(row);
  field(row, 'time').focus();
}

function setProject(row, { id, label }) {
  row.dataset.project = id;
  const text = row.querySelector('[data-label]');
  text.textContent = label;
  text.hidden = false;
  row.querySelector('[data-choose]')?.remove();
  rowButton(row, 'repeat').hidden = false;
}

const labelOf = (row) => row.querySelector('[data-label]').textContent;

/** The entry of a row as this page last saw it, or null for a new row. */
function seenEntry({ dataset }) {
  if (!dataset.entry) return null;
  return { id: Number(dataset.entry), minutes: Number(dataset.minutes), note: dataset.note };
}

/** Reads a time like the server does. It only feeds the total; the server checks the value. */
function parseMinutes(text) {
  const match = text
    .normalize('NFKC')
    .trim()
    .match(/^(\d{1,4})(?::(\d{1,2})|\.(\d{1,4}))?$/);
  if (!match) return 0;
  const [, hours, minutes = '0', fraction = '0'] = match;
  if (Number(minutes) > 59) return 0;
  const total = Number(hours) * 60 + Number(minutes) + Math.round(Number(`0.${fraction}`) * 60);
  return total <= 24 * 60 ? total : 0;
}

/** Shows what follows from the inputs: the day's total, and whether there is a change to undo. */
function showState() {
  const total = rows().reduce((sum, row) => sum + parseMinutes(field(row, 'time').value), 0);
  document.querySelector('#day-total').textContent = formatMinutes(total);
  document.querySelector('#revert').hidden = !isAnyDirty();
}

const formatMinutes = (minutes) =>
  `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, '0')}`;

// Messages

function say(message) {
  document.querySelector('#saved').textContent = message;
}

function showError(message) {
  const error = document.querySelector('#sheet-error');
  error.textContent = message;
  error.hidden = !message;
}

let nextId = 0;
const ensureId = (element) => (element.id ||= `sheet-${++nextId}`);

/** The input that an error of a row belongs to. */
const erroneous = (row, name) =>
  (name === 'project' && row.querySelector('[data-choose] input')) || field(row, 'time');

function showProblem(row, name, message) {
  const text = row.querySelector(`[data-error="${name}"]`);
  text.textContent = message;
  (text.closest('tr[hidden]') ?? text).hidden = false;
  const input = erroneous(row, name);
  input.setAttribute('aria-invalid', 'true');
  input.setAttribute('aria-describedby', ensureId(text));
  return input;
}

function clearProblems(row) {
  for (const text of row.querySelectorAll('[data-error]')) {
    text.textContent = '';
    (text.dataset.error === 'time' ? text.closest('tr') : text).hidden = true;
  }
  for (const input of row.querySelectorAll('[aria-invalid]')) {
    input.removeAttribute('aria-invalid');
    input.removeAttribute('aria-describedby');
  }
}

/** Takes over what became of an entry, so that saving again overwrites it knowingly. */
function acceptConflict(row, { current }) {
  if (current) {
    row.dataset.minutes = current.minutes;
    row.dataset.note = current.note;
    rebase(field(row, 'time'), current.time);
    rebase(field(row, 'note'), current.note);
    rowButton(row, 'restore').hidden = false;
  } else {
    delete row.dataset.entry;
    for (const input of fields(row)) {
      const { value } = input;
      input.defaultValue = '';
      input.value = value;
    }
    rowButton(row, 'delete').hidden = true;
    rowButton(row, 'restore').hidden = true;
    rowButton(row, 'remove').hidden = false;
  }
  showState();
}

/** Changes the saved value of an input, and what it shows unless the user typed something. */
function rebase(input, saved) {
  const value = input.value === input.defaultValue ? saved : input.value;
  input.defaultValue = saved;
  input.value = value;
}

// Requests

/** Sends a change and returns the outcome. `doing` names it in the messages. */
async function send(url, body, doing) {
  let response;
  try {
    response = await fetch(url, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({
        member: Number(form.dataset.member),
        day: form.dataset.day,
        ...body,
      }),
    });
    if (response.ok) return await response.json();
  } catch {
    return {
      message:
        `サーバーから応答がなく、${doing}できたか分かりません。入力した値は残っています。` +
        '別のタブでこの日の記録を確かめてください。',
    };
  }
  if (response.status === 401) {
    return {
      message:
        `操作するユーザーが選ばれていないため、${doing}できませんでした。入力した値は残っています。` +
        '別のタブでユーザーを選んでから、もう一度操作してください。',
    };
  }
  return {
    message: `${doing}できませんでした。入力した値は残っています。時間をおいて、もう一度操作してください。`,
  };
}

/** Returns the page as the server renders it now. */
async function currentPage() {
  const response = await fetch(location.href);
  if (!response.ok) throw new Error(`status ${response.status}`);
  return new DOMParser().parseFromString(await response.text(), 'text/html');
}

/** Replaces the calendar, without losing the place in it. */
function showCalendar(page) {
  const scrolled = document.querySelector('#calendar-scroll').scrollLeft;
  document.querySelector('#calendar').replaceWith(page.querySelector('#calendar'));
  document.querySelector('#calendar-scroll').scrollLeft = scrolled;
}

/** Replaces the rows, and keeps the offers to restore a deleted entry about where they were. */
function showRows(page) {
  const old = [...document.querySelectorAll('#rows tbody')];
  const table = page.querySelector('#rows');
  document.querySelector('#rows').replaceWith(table);
  for (const [index, row] of old.entries()) {
    if ('deleted' in row.dataset) table.insertBefore(row, table.tBodies[index] ?? null);
  }
}

/** Saves the changed rows, and returns whether nothing is left to save. */
async function save() {
  const changed = rows().filter(isDirty);
  rows().forEach(clearProblems);
  showError('');
  say('');
  if (changed.length === 0) return true;

  const table = document.querySelector('#rows');
  const typing = table.contains(document.activeElement);
  // Keeps what is typed from getting lost. It stays so after saving, until the rows are
  // replaced or the page is left.
  table.inert = true;
  say('保存しています。');
  const { message, problems = [] } = await send(
    form.dataset.save,
    {
      rows: changed.map((row) => ({
        entry: seenEntry(row),
        project_id: row.dataset.project ? Number(row.dataset.project) : null,
        time: field(row, 'time').value,
        note: field(row, 'note').value,
      })),
    },
    '保存',
  );
  if (!message && problems.length === 0) return true;

  table.inert = false;
  say('');
  const inputs = problems.map(({ row, field: name, message: problem, conflict }) => {
    if (conflict) acceptConflict(changed[row], conflict);
    return showProblem(changed[row], name, problem);
  });
  const count = new Set(problems.map(({ row }) => row)).size;
  showError(message ?? `${count}行に誤りがあるため、どの行も保存していません。`);
  if (inputs.length > 0) inputs[0].focus();
  else if (typing) saveButton.focus();
  return false;
}

async function saveAndStay() {
  if (!isAnyDirty()) {
    say('変更はありません。');
    return;
  }
  const typing = document.querySelector('#rows').contains(document.activeElement);
  if (!(await save())) return;
  try {
    const page = await currentPage();
    showCalendar(page);
    showRows(page);
  } catch {
    // The rows are saved, but the page cannot show them.
    leaving = true;
    location.reload();
    return;
  }
  if (typing) saveButton.focus();
  showState();
  say('保存しました。');
}

/** Puts the table back to what was recorded when it was opened or last saved. */
function revert() {
  for (const row of rows()) {
    clearProblems(row);
    // Only added rows can be removed without deleting an entry.
    if (!rowButton(row, 'remove').hidden) row.remove();
    for (const input of fields(row)) input.value = input.defaultValue;
    rowButton(row, 'restore').hidden = true;
  }
  showError('');
  showState();
  saveButton.focus();
  say('変更を取り消しました。');
}

/** Deletes the entry of a row at once, and offers to restore it in the same place. */
async function remove(row) {
  if (!row.isConnected) return;
  const entry = seenEntry(row);
  clearProblems(row);
  showError('');
  say('');
  const { message, conflict } = await send(form.dataset.delete, { entry }, '削除');
  if (conflict) {
    acceptConflict(row, conflict);
    showProblem(row, 'time', message);
    rowButton(row, 'delete').focus();
    return;
  }
  if (message) {
    showError(message);
    return;
  }

  const offer = document.querySelector('#deleted-row').content.cloneNode(true).firstElementChild;
  const text = `${labelOf(row)} ${formatMinutes(entry.minutes)}${entry.note && `「${entry.note}」`}`;
  offer.dataset.project = row.dataset.project;
  offer.dataset.minutes = entry.minutes;
  offer.dataset.note = entry.note;
  offer.querySelector('[data-text]').textContent = `${text} を削除しました。`;
  row.replaceWith(offer);
  offer.querySelector('button').focus();
  showState();
  say('削除しました。「元に戻す」で戻せます。');
  // An old calendar is no reason to report a failure: the entry is gone.
  await currentPage().then(showCalendar, () => {});
}

/** Records a deleted entry again. */
async function restore(offer) {
  if (!offer.isConnected) return;
  const { project, minutes, note } = offer.dataset;
  const error = offer.querySelector('[data-error]');
  error.hidden = true;
  const row = {
    entry: null,
    project_id: Number(project),
    time: formatMinutes(Number(minutes)),
    note,
  };
  const { message, problems = [] } = await send(form.dataset.save, { rows: [row] }, '復元');
  const problem = message ?? problems[0]?.message;
  if (problem) {
    error.textContent = problem;
    error.hidden = false;
    return;
  }

  const known = new Set(rows().map(({ dataset }) => dataset.entry));
  try {
    const page = await currentPage();
    const restored = [...page.querySelectorAll('#rows tbody')].find(
      ({ dataset }) =>
        dataset.entry &&
        !known.has(dataset.entry) &&
        dataset.project === project &&
        dataset.minutes === minutes &&
        dataset.note === note,
    );
    showCalendar(page);
    if (restored) {
      offer.replaceWith(restored);
      field(restored, 'time').focus();
    } else {
      offer.remove();
    }
    say('元に戻しました。');
  } catch {
    // Offering it again would record it twice.
    offer.remove();
    showError('元に戻しましたが、表を更新できませんでした。ページを再読み込みしてください。');
  }
  showState();
}

// Leaving

let destination;

/** Whether a URL is of this page, for any day and person. */
const isSheet = (url) => new URL(url, location.href).pathname === location.pathname;

/** Asks whether to leave without saving. Closing the dialog in any other way means no. */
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

/**
 * Goes to another day or person once the changes are saved, or stays if they cannot be. Another
 * page is no reason to save them, so that asks whether to lose them.
 */
async function leave(url) {
  // The last choice counts if there are several while saving.
  const waiting = destination !== undefined;
  destination = url;
  if (waiting) return;
  let saved = false;
  let failed = false;
  const canLeave = await inTurn(async () => {
    if (!form || !isAnyDirty()) return true;
    if (!isSheet(destination)) return confirmLoss();
    saved = await save();
    failed = !saved;
    return saved;
  });
  const target = destination;
  destination = undefined;
  if (failed) {
    const error = document.querySelector('#sheet-error');
    showError(
      `${error.textContent}ページは移っていません。「変更を取り消す」を押すと、保存せずに移れます。`,
    );
    // The link may be far above. A wrong row already has the focus, with its own message.
    if (!document.querySelector('#rows [aria-invalid]')) error.scrollIntoView({ block: 'nearest' });
    // The field names the member whose time is still shown.
    if (memberSelect) {
      const shown = [...memberSelect.options].find((option) => option.defaultSelected);
      memberSelect.value = shown.value;
    }
  }
  if (!canLeave) return;
  leaving = true;
  if (isSheet(target)) {
    sessionStorage.setItem(SCROLL_KEY, String(scrollY));
    if (saved) {
      const day = document.querySelector('#day-heading').textContent.trim();
      sessionStorage.setItem(SAVED_KEY, `${day}の変更を保存しました。`);
    }
  }
  location.href = target;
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

// Closing and reloading leave no time to ask, so the browser's own warning has to do.
addEventListener('beforeunload', (event) => {
  if (!leaving && form && isAnyDirty()) event.preventDefault();
});

// The browser's back button can bring back the page as it was before its changes were saved.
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
    clearProblems(row);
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

form?.addEventListener('submit', (event) => {
  event.preventDefault();
  void inTurn(saveAndStay);
});

document.querySelector('#revert')?.addEventListener('click', () => void inTurn(revert));

form?.addEventListener('input', ({ target }) => {
  say('');
  if (!isSearch(target)) showState();
  else if (target.value.trim()) openList(target);
  else closeList(target);
});

form?.addEventListener('keydown', (event) => {
  // Enter and the arrows belong to the input method while it converts.
  if (event.isComposing) return;
  if (isSearch(event.target)) searchKey(event);
  else if (event.key === 'Tab' && !event.shiftKey && event.target.name === 'note') noteTab(event);
});

form?.addEventListener('focusout', ({ target }) => {
  if (isSearch(target)) closeList(target);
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
    void inTurn(() => remove(row));
  } else if (action === 'undo') {
    void inTurn(() => restore(row));
  } else if (action === 'remove') {
    const all = rows();
    const next = all[all.indexOf(row) + 1] ?? all[all.indexOf(row) - 1];
    row.remove();
    showState();
    (next ? field(next, 'time') : document.querySelector('#add-row')).focus();
  } else if (action === 'restore') {
    for (const input of fields(row)) input.value = input.defaultValue;
    target.closest('button').hidden = true;
    clearProblems(row);
    showState();
    field(row, 'time').focus();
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

const saved = sessionStorage.getItem(SAVED_KEY);
sessionStorage.removeItem(SAVED_KEY);
if (saved && form) say(saved);

// The browser may have put back what was typed before a reload.
if (form) showState();
