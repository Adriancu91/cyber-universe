// Pieces of HTML put in the page, searched, then replaced.
const root = document.body.appendChild(document.createElement('div'));
let n = 0;
for (let i = 0; i < 150; i++) {
  root.innerHTML = `<table>${'<tr class="r"><td>1</td><td><a href="#">x</a></td></tr>'.repeat(30)}</table>`;
  for (const a of root.querySelectorAll('tr.r a')) n += a.textContent.length;
  n += root.querySelectorAll('td').length;
}
check(n === 150 * 90);
