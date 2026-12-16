// Promises, timers and a MutationObserver: the small jobs of a page.
const box = document.body.appendChild(document.createElement('div'));
let seen = 0, n = 0;
new MutationObserver((l) => { seen += l.length; }).observe(box, { childList: true, attributes: true, subtree: true });
(async () => {
  for (let i = 0; i < 3000; i++) {
    const s = document.createElement('span');
    box.appendChild(s);
    s.setAttribute('k', i);
    if (i % 3 === 0) await null;
  }
  for (let i = 0; i < 500; i++) await new Promise((r) => setTimeout(r, 0));
  n = 1;
  await null;
  check(seen === 6000 && n === 1);
})();
