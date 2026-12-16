// Attributes, classes, style and dataset of one element at a time.
const e = document.body.appendChild(document.createElement('div'));
let n = 0;
for (let i = 0; i < 15000; i++) {
  e.setAttribute('title', 't' + i);
  if (e.getAttribute('title') === 't' + i) n++;
  e.classList.toggle('activ');
  e.id = 'x' + (i & 7);
  e.style.width = (i & 63) + 'px';
  e.dataset.rand = i;
}
check(n === 15000 && e.dataset.rand === '14999');
