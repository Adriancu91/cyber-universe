// Strings: building char by char, scanning, splitting, slicing, case, template literals.
(function () {
  let s = '';
  for (let i = 0; i < 60000; i++) s += String.fromCharCode(97 + (i * 7) % 26);
  let h = 0;
  for (let i = 0; i < s.length; i++) h = (h * 31 + s.charCodeAt(i)) | 0;
  let vowels = 0;
  for (let i = 0; i < s.length; i++) { const c = s[i]; if (c === 'a' || c === 'e' || c === 'i' || c === 'o' || c === 'u') vowels++; }
  if (vowels < 11000) throw new Error('vowels ' + vowels);
  const words = [];
  for (let i = 0; i + 6 < s.length; i += 6) words.push(s.slice(i, i + 6));
  let out = '';
  for (const w of words) out += `<li class="${w}">${w.toUpperCase()}</li>\n`;
  const lines = out.split('\n');
  if (lines.length !== words.length + 1) throw new Error('lines');
  let n = 0;
  for (const l of lines) { if (l.indexOf('ABC') >= 0) n++; if (l.startsWith('<li') && l.endsWith('</li>')) n++; n += l.trim().substring(3, 9).length; }
  const j = words.join('-').replace(/-/g, '_').split('_').reverse().join('');
  if (j.length !== words.length * 6 || n < 1000 || h === 0) throw new Error('str');
})();
