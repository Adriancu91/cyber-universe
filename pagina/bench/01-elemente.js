// New elements: make, give a class and a text, put in the page.
const root = document.createElement('div');
document.body.appendChild(root);
for (let i = 0; i < 20000; i++) {
  const e = document.createElement('div');
  e.className = 'rand';
  e.textContent = 'r' + i;
  root.appendChild(e);
}
check(root.childNodes.length === 20000 && root.lastChild.textContent === 'r19999');
