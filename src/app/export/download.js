// Hands over the CSV files of the page for exporting. Keeps the period of a file the same as
// the one of the totals on the page, and explains a failure without leaving the page.

const period = document.querySelector('#period');
const changed = document.querySelector('#period-changed');
const failed = document.querySelector('#download-error');
const forms = [...document.querySelectorAll('form[data-download]')];

/** Allows downloads only while the dates are those that the page shows. */
function checkPeriod() {
  const stale = ['from', 'to'].some(
    (name) => period.elements[name].value !== period.elements[name].defaultValue,
  );
  for (const form of forms) form.querySelector('button').disabled = stale;
  if (changed) changed.hidden = !stale;
}

function problemOf({ status }) {
  if (status === 403) return 'CSVを出力する権限がありません。';
  return 'CSVを出力できませんでした。時間をおいて、もう一度押してください。';
}

async function download(form) {
  failed.hidden = true;
  let problem;
  try {
    const response = await fetch(`${form.action}?${new URLSearchParams(new FormData(form))}`);
    // Anything else is an error, or a page that the request was sent on to.
    if (response.ok && response.headers.get('content-type')?.startsWith('text/csv')) {
      const link = document.createElement('a');
      link.href = URL.createObjectURL(await response.blob());
      link.download = form.dataset.download;
      link.click();
      // The browser needs the data for a moment after the click.
      setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
      return;
    }
    problem = problemOf(response);
  } catch {
    problem = 'サーバーから応答がなく、CSVを出力できませんでした。もう一度押してください。';
  }
  failed.textContent = problem;
  failed.hidden = false;
}

period?.addEventListener('input', checkPeriod);
// The browser can bring back dates that were typed before.
addEventListener('pageshow', () => period && checkPeriod());

for (const form of forms) {
  form.addEventListener('submit', (event) => {
    event.preventDefault();
    void download(form);
  });
}
