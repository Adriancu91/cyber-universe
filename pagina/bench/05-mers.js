// Walking a tree of 4,000 nodes by its links, ten times.
const root = document.body.appendChild(document.createElement('div'));
root.innerHTML = '<section><h2>T</h2><p>a <i>b</i> c</p></section>'.repeat(500);
let n = 0;
const walk = (x) => { n += x.nodeType; for (let c = x.firstChild; c !== null; c = c.nextSibling) walk(c); };
for (let i = 0; i < 10; i++) walk(root);
for (let i = 0; i < 20; i++) for (const p of root.querySelectorAll('p')) if (p.parentNode.parentNode === root) n++;
check(n > 40000);
