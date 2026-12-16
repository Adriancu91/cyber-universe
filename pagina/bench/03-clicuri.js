// Clicks on a list, with one listener for the whole list (as React and jQuery do).
const ul = document.body.appendChild(document.createElement('ul'));
ul.innerHTML = '<li data-k="1"><b>unu</b></li>'.repeat(50);
let n = 0;
ul.addEventListener('click', (ev) => { const li = ev.target.closest('li'); if (li) n += +li.dataset.k; });
const all = [...ul.querySelectorAll('b')];
for (let i = 0; i < 6000; i++) all[i % 50].click();
check(n === 6000);
