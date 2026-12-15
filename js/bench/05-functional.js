// Array methods with callbacks, destructuring, spread, sorting with a comparator.
(function () {
  const people = [];
  for (let i = 0; i < 12000; i++) people.push({ id: i, age: (i * 37) % 90, name: 'p' + (i % 500), tags: [i % 3, i % 5] });
  let total = 0;
  for (let r = 0; r < 3; r++) {
    const adults = people.filter(p => p.age >= 18).map(({ id, age, name }) => ({ id, age, key: name + ':' + age }));
    const sum = adults.reduce((acc, p) => acc + p.age, 0);
    const copy = [...adults].sort((a, b) => a.age - b.age || a.id - b.id);
    let prev = -1;
    copy.forEach(p => { if (p.age < prev) throw new Error('sort'); prev = p.age; });
    const merged = adults.slice(0, 3000).map(p => ({ ...p, old: p.age > 60 }));
    total += sum + merged.filter(p => p.old).length + people.flatMap(p => p.tags).length + (people.some(p => p.age > 100) ? 1 : 0) + people.findIndex(p => p.id === 9000);
  }
  if (total < 1000000) throw new Error('total ' + total);
})();
