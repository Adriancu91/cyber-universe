// Events that go up through ten levels, with three listeners on the way.
let e = document.body, n = 0;
for (let i = 0; i < 10; i++) e = e.appendChild(document.createElement('div'));
e.addEventListener('salut', () => n++);
e.parentNode.parentNode.addEventListener('salut', (ev) => { if (ev.target === e) n++; });
document.addEventListener('salut', () => n++, true);
for (let i = 0; i < 10000; i++) e.dispatchEvent(new CustomEvent('salut', { bubbles: true, detail: i }));
check(n === 30000);
