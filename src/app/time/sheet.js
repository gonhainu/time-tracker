// The behavior of the page for entering time: adding rows, saving, deleting, and guarding
// changes that are not saved yet. The server renders every row and decides what is valid.

const form = document.querySelector('#sheet');
const memberSelect = document.querySelector('#member');
const SCROLL_KEY = 'time-scroll';

/** Set once the page is on its way out, to not ask about unsaved changes again. */
let leaving = false;
let busy = false;

// Rows

const rows = () => [...document.querySelectorAll('#rows tbody')];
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

function showTotal() {
  const total = rows().reduce((sum, row) => sum + parseMinutes(field(row, 'time').value), 0);
  document.querySelector('#day-total').textContent =
    `${Math.floor(total / 60)}:${String(total % 60).padStart(2, '0')}`;
}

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
  showTotal();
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

/** Shows what is recorded now, without losing the place on the page. */
async function refresh({ keepRows = false } = {}) {
  try {
    const response = await fetch(location.href);
    if (!response.ok) throw new Error(`status ${response.status}`);
    const page = new DOMParser().parseFromString(await response.text(), 'text/html');
    const scrolled = document.querySelector('#calendar-scroll').scrollLeft;
    for (const selector of keepRows ? ['#calendar'] : ['#calendar', '#rows']) {
      document.querySelector(selector).replaceWith(page.querySelector(selector));
    }
    document.querySelector('#calendar-scroll').scrollLeft = scrolled;
  } catch {
    // The change itself went through. Unsaved rows are worth more than a fresh calendar.
    if (keepRows) return;
    leaving = true;
    location.reload();
  }
}

/** Saves the changed rows, and returns whether nothing is left to save. */
async function save() {
  if (busy) return false;
  const changed = rows().filter(isDirty);
  rows().forEach(clearProblems);
  showError('');
  say('');
  if (changed.length === 0) {
    say('変更はありません。');
    return true;
  }

  busy = true;
  const table = document.querySelector('#rows');
  const typing = table.contains(document.activeElement);
  // Keeps what is typed from getting lost when the saved rows replace these.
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
  table.inert = false;
  busy = false;

  if (message || problems.length > 0) {
    say('');
    const inputs = problems.map(({ row, field: name, message: problem, conflict }) => {
      if (conflict) acceptConflict(changed[row], conflict);
      return showProblem(changed[row], name, problem);
    });
    const count = new Set(problems.map(({ row }) => row)).size;
    showError(message ?? `${count}行に誤りがあるため、どの行も保存していません。`);
    if (inputs.length > 0) inputs[0].focus();
    else if (typing) form.querySelector('[type="submit"]').focus();
    return false;
  }
  return true;
}

async function saveAndStay() {
  if (busy || !(await save())) return;
  if (!isAnyDirty()) return;
  const typing = document.querySelector('#rows').contains(document.activeElement);
  await refresh();
  if (typing || document.activeElement === document.body) {
    form.querySelector('[type="submit"]').focus();
  }
  showTotal();
  say('保存しました。');
}

async function remove(row) {
  const { dayLabel } = form.dataset;
  const { minutes, note } = seenEntry(row);
  const time = `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, '0')}`;
  document.querySelector('#delete-target').textContent =
    `${dayLabel} ${labelOf(row)} ${time}${note && `「${note}」`}`;
  if ((await ask(document.querySelector('#delete'))) !== 'delete' || busy) return;

  busy = true;
  clearProblems(row);
  showError('');
  say('');
  const { message, conflict } = await send(form.dataset.delete, { entry: seenEntry(row) }, '削除');
  busy = false;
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
  row.remove();
  await refresh({ keepRows: isAnyDirty() });
  showTotal();
  document.querySelector('#day-heading').focus({ preventScroll: true });
  say('削除しました。');
}

/** Opens a dialog and returns the value of the pressed button, or `stay` if it was closed. */
function ask(dialog) {
  dialog.returnValue = 'stay';
  dialog.showModal();
  return new Promise((resolve) => {
    dialog.addEventListener('close', () => resolve(dialog.returnValue), { once: true });
  });
}

for (const dialog of document.querySelectorAll('dialog')) {
  dialog.addEventListener('click', ({ target }) => {
    const button = target.closest('button[value]');
    if (button) dialog.close(button.value);
  });
}

// Leaving

/** Goes to another page, after asking what to do with unsaved changes. */
async function leave(url) {
  if (form && isAnyDirty()) {
    const answer = await ask(document.querySelector('#leave'));
    if (answer === 'stay') return false;
    if (answer === 'save' && !(await save())) return false;
  }
  leaving = true;
  if (new URL(url, location.href).pathname === location.pathname) {
    sessionStorage.setItem(SCROLL_KEY, String(scrollY));
  }
  location.href = url;
  return true;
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

memberSelect?.addEventListener('change', async () => {
  const query = new URLSearchParams(new FormData(memberSelect.form));
  if (!(await leave(`?${query}`))) {
    memberSelect.value = [...memberSelect.options].find((option) => option.defaultSelected).value;
  }
});

addEventListener('beforeunload', (event) => {
  if (!leaving && form && isAnyDirty()) event.preventDefault();
});

// The browser's back button can bring back the page as it was before a change.
addEventListener('pageshow', ({ persisted }) => {
  if (!persisted) return;
  leaving = false;
  if (!form || !isAnyDirty()) location.reload();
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
  const next = event.target.closest('tbody').nextElementSibling;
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
  void saveAndStay();
});

form?.addEventListener('input', ({ target }) => {
  say('');
  if (!isSearch(target)) showTotal();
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
    void remove(row);
  } else if (action === 'remove') {
    const next = row.nextElementSibling ?? row.previousElementSibling;
    row.remove();
    showTotal();
    const input = next?.matches('tbody') ? field(next, 'time') : document.querySelector('#add-row');
    input.focus();
  } else if (action === 'restore') {
    for (const input of fields(row)) input.value = input.defaultValue;
    target.closest('button').hidden = true;
    clearProblems(row);
    showTotal();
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
