// What the runtime does not cover on the pages that register things: opening the dialog, moving
// the focus along with a form that opens and closes, and explaining a request that failed.

/** The button that opened the form or the dialog last. */
let opener;
let focused;

const failures = () => document.querySelectorAll('[data-failure], #list-failure');

document.addEventListener(
  'click',
  ({ target }) => {
    const button = target.closest('button');
    if (!button) return;
    if (button.id) opener = button.id;
    for (const failure of failures()) failure.hidden = true;
    const dialog = document.querySelector('#delete');
    if (button.dataset.dialog === 'open') dialog.showModal();
    if (button.dataset.dialog === 'close') dialog.close();
  },
  // Before the runtime's own handlers.
  { capture: true },
);

// The server renders the form when it opens and leaves it out when it closes.
new MutationObserver(() => {
  const field = document.querySelector('[data-focus]');
  if (field === focused) return;
  focused = field;
  if (field) field.focus();
  else if (opener) document.getElementById(opener)?.focus();
}).observe(document.querySelector('main'), { childList: true, subtree: true });

// The runtime rejects a promise when the server fails or does not answer.
addEventListener('unhandledrejection', () => {
  const place = document.querySelector('dialog[open], form') ?? document;
  const failure = place.querySelector('[data-failure]');
  if (failure) failure.hidden = false;
});

// It only logs that a list could not be rendered again, so a press would seem to do nothing.
const send = window.fetch;
window.fetch = async (...request) => {
  const isList = String(request[0]?.url ?? request[0]).includes('/runtime/shards/');
  const showFailure = () => {
    if (isList) document.querySelector('#list-failure').hidden = false;
  };
  try {
    const response = await send(...request);
    if (!response.ok) showFailure();
    return response;
  } catch (error) {
    // A newer request replaces the one before it.
    if (error.name !== 'AbortError') showFailure();
    throw error;
  }
};
