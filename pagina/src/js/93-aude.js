// What somebody hears who does not see the page (WAI-ARIA 1.3, Core-AAM, AccName 1.2, HTML-AAM, SVG-AAM): for each element its
// role, its name, its description, its states, and what is inside it. Nothing is kept between two questions of the page engine (a style
// may change without us knowing); inside one, what has been found is remembered (`memo`).

const heard = (() => {
  let made = null;
  return () => (made ??= make());
  function make() {
    const words = (t) => new Set(t.split(' '));
    const ROLES = words('alert alertdialog application article banner blockquote button caption cell checkbox code columnheader combobox comment complementary contentinfo definition deletion dialog directory document emphasis feed figure form ' +
      'generic grid gridcell group heading image img insertion link list listbox listitem log main mark marquee math menu menubar menuitem menuitemcheckbox menuitemradio meter navigation none note option paragraph presentation progressbar radio radiogroup ' +
      'region row rowgroup rowheader scrollbar search searchbox sectionfooter sectionheader separator slider spinbutton status strong subscript suggestion superscript switch tab table tablist tabpanel term textbox time timer toolbar tooltip tree treegrid treeitem ' +
      'graphics-document graphics-object graphics-symbol');
    const BOOK = words('abstract acknowledgments afterword appendix backlink biblioentry bibliography biblioref chapter colophon conclusion cover credit credits dedication endnote endnotes epigraph epilogue errata example footnote foreword glossary ' +
      'glossref index introduction noteref notice pagebreak pagefooter pageheader pagelist part preface prologue pullquote qna subtitle tip toc');
    const SAME = { img: 'image', presentation: 'none', directory: 'list' };
    const PLAIN = { __proto__: null };
    for (const l of ('address:group article:article blockquote:blockquote body:generic button:button caption:caption code:code datalist:listbox dd:definition del:deletion details:group dfn:term dialog:dialog dir:list dt:term em:emphasis fieldset:group ' +
      'figure:figure h1:heading h2:heading h3:heading h4:heading h5:heading h6:heading hgroup:group hr:separator html:document ins:insertion main:main mark:mark math:math menu:list meter:meter nav:navigation ol:list optgroup:group option:option ' +
      'output:status p:paragraph progress:progressbar s:deletion strike:deletion search:search strong:strong sub:subscript sup:superscript table:table tbody:rowgroup textarea:textbox tfoot:rowgroup thead:rowgroup time:time tr:row ul:list').split(' ')) {
      const [k, v] = l.split(':');
      PLAIN[k] = v;
    }
    // (No role says what they are; HTML-AAM gives them a word of their own.)
    for (const k of 'abbr audio canvas cite col colgroup dl embed figcaption iframe kbd label legend map object rp rt ruby var video'.split(' ')) PLAIN[k] = `html-${k}`;
    const INPUTS = { button: 'button', checkbox: 'checkbox', image: 'button', number: 'spinbutton', radio: 'radio', range: 'slider', reset: 'button', submit: 'button', search: 'searchbox', email: 'textbox', password: 'textbox', tel: 'textbox', text: 'textbox', url: 'textbox' };
    /** Their name may come from what is inside them. */
    const SPOKEN = words('button cell checkbox columnheader comment gridcell heading link menuitem menuitemcheckbox menuitemradio option radio row rowheader switch tab tooltip treeitem doc-backlink doc-biblioref doc-glossref doc-noteref html-summary');
    /** Nothing inside them is told apart ("children presentational"), except for what can have the focus. */
    const WHOLE = words('button checkbox image menuitemcheckbox menuitemradio meter option progressbar radio scrollbar separator slider switch tab graphics-symbol');
    const ANY = 'atomic busy controls current describedby description details dropeffect flowto grabbed keyshortcuts label labelledby live owns relevant roledescription braillelabel brailleroledescription'.split(' ').map((a) => `aria-${a}`);
    const LISTED = words('list');

    let memo;
    const begin = () => { memo = { roles: new Map(), display: new Map(), visibility: new Map(), owners: null, tags: new Map(), counters: new Map(), placed: null }; };
    const displayAt = (id) => { let v = memo.display.get(id); if (v === undefined) memo.display.set(id, v = displayOf(id)); return v; };
    const visibilityAt = (id) => { let v = memo.visibility.get(id); if (v === undefined) memo.visibility.set(id, v = hStyle(id, 'visibility') ?? ''); return v; };

    const squeeze = (t) => t.replace(/[\t\n\f\r ]+/g, ' ').replace(/^ | $/g, '');
    const blank = (t) => /^[\t\n\f\r ]*$/.test(t);
    const el = (id) => S(wrap(id));
    const isHtml = (s, ...names) => s.ns === HTML && names.includes(s.local);
    const upFrom = function* (s) { for (let x = shownParent(s); x; x = shownParent(x)) if (x.k === ELEMENT) yield x; };
    /** An ARIA attribute, or what the class of a custom element says instead. */
    const aria = (s, name) => hAttr(s.id, name) ?? (s.internals ? ariaInternal(s, name) : null);
    const ariaInternal = (s, name) => { const a = S(s.internals).aria, m = ARIA.find((x) => x[1] === name); return (m && a[m[0]]) ?? null; };
    const says = (s, name) => { const v = aria(s, name); return v === null || blank(v) ? null : v; };
    const named = (s, name) => { const l = ariaRefs(s, name); return l ?? []; };

    // ---- the tree as it is shown (slots, shadow trees, `aria-owns`)

    const isSlot = (s) => X.shadowsUsed && isHtml(s, 'slot') && rootState(s).host;
    function kids(s) {
      let l;
      if (s.shadow) l = hChildren(S(s.shadow).id);
      else if (isSlot(s)) { l = slotNodes(s).map((n) => S(n).id); if (l.length === 0) l = hChildren(s.id); } else if (s.k === ELEMENT && isHtml(s, 'details') && hAttr(s.id, 'open') === null) { const f = firstSummary(s.self); l = f === null ? [] : [S(f).id]; } else l = hChildren(s.id);
      return l.filter((c) => { const k = hKind(c); return k === ELEMENT || k === TEXT || k === CDATA; }).map(el);
    }
    /** What `aria-owns` moves: { of: element → its new parent, by: element → what it takes }. */
    function owners() {
      if (memo.owners !== null) return memo.owners;
      const owning = (memo.owners = { of: new Map(), by: new Map() });
      for (const w of X.windows) {
        if (S(w).dead) continue;
        const roots = [S(S(w).api.document).id];
        for (let i = 0; i < roots.length; i++) {
          for (const id of hQuery(roots[i], '[aria-owns]', false)) own(owning, el(id));
          if (X.shadowsUsed) for (const id of hElements(roots[i])) { const r = wrappers[id] === undefined ? null : S(wrappers[id]).shadow; if (r) roots.push(S(r).id); }
        }
      }
      return owning;
    }
    function own(owning, s) {
      if (gone(s) || quietly(s)) return;
      const l = named(s, 'aria-owns').map(S).filter((x) => x !== s && !owning.of.has(x) && !gone(x) && ![...upFrom(s)].includes(x));
      for (const x of l) owning.of.set(x, s);
      if (l.length) owning.by.set(s, l);
    }
    /** What is inside it for the listener. */
    function inside(s) {
      const o = owners();
      if (o.of.size === 0) return kids(s);
      return [...kids(s).filter((x) => !o.of.has(x) || o.of.get(x) === s && !o.by.get(s).includes(x)), ...(o.by.get(s) ?? [])];
    }
    const outside = (s) => { const o = owners().of.get(s); return o ?? shownParent(s); };
    const around = function* (s) { for (let x = outside(s), n = 0; x && n < 5000; x = outside(x), n++) if (x.k === ELEMENT) yield x; };

    // ---- what is not there for anybody, and what is only not told

    /** Not shown by itself? (Not asking what is around it.) */
    function unseen(s) {
      if (s.k !== ELEMENT) return false;
      if (s.ns === HTML && (s.local === 'area' || s.local === 'map')) return hAttr(s.id, 'hidden') !== null;
      const d = displayAt(s.id);
      if (d === 'none' || (d === 'contents' && s.ns === HTML && REPLACED.has(s.local))) return true;
      return (s.ns === HTML && s.local === 'input' && inputType(s) === 'hidden') || (s.ns === SVG && (NEVER.has(s.local)));
    }
    const NEVER = words('clipPath defs desc filter linearGradient marker mask metadata pattern radialGradient script stop style symbol title animate animateMotion animateTransform set');
    const invisible = (s) => { for (let x = s; x; x = shownParent(x)) if (x.k === ELEMENT) { const v = visibilityAt(x.id); return v === 'hidden' || v === 'collapse'; } return false; };
    /** Is it, or something around it, not shown at all? */
    function gone(s) {
      if (!connected(s)) return true;
      let from = null;
      for (let x = s; x; from = x, x = shownParent(x)) {
        if (x.k !== ELEMENT) continue;
        if (unseen(x)) return true;
        if (from !== null && isHtml(x, 'details') && hAttr(x.id, 'open') === null && firstSummary(x.self) !== from.self) return true;
        if (from !== null && hStyle(x.id, 'content-visibility') === 'hidden') return true;
      }
      return invisible(s);
    }
    const silent = (s) => s.k === ELEMENT && aria(s, 'aria-hidden') === 'true';
    const quietly = (s) => { if (silent(s)) return true; for (const x of around(s)) if (silent(x)) return true; return false; };
    /** Nothing of it is told: itself, or because of what is around it. */
    const hushed = (s) => gone(s) || quietly(s) || (s.k === ELEMENT && maybeInert(s));

    // ---- the role

    /** Has its author named it? (Then a `<section>` is a place to go to.) */
    function given(s, title = true) {
      if (named(s, 'aria-labelledby').some((x) => !blank(compute(S(x), { seen: new Set(), referred: true, all: gone(S(x)) || quietly(S(x)) })))) return true;
      return says(s, 'aria-label') !== null || (title && !blank(hAttr(s.id, 'title') ?? ''));
    }
    const touches = (s) => canFocus(s);
    /** A role `none` that does not count: the element can have the focus, or something is said about it. */
    const matters = (s) => touches(s) || ANY.some((a) => says(s, a) !== null);
    function written(s) {
      const t = aria(s, 'role');
      if (t === null) return null;
      for (const w of lower(t).split(/[\t\n\f\r ]+/)) {
        if (!(ROLES.has(w) || (w.startsWith('doc-') && BOOK.has(w.slice(4))))) continue;
        const r = SAME[w] ?? w;
        if ((r === 'region' || r === 'form') && !given(s)) continue;
        if (r === 'none' && matters(s)) continue;
        return r;
      }
      return null;
    }
    const scopes = (s) => { for (const x of upFrom(s)) if (isHtml(x, 'article', 'aside', 'nav', 'section')) return x; return null; };
    /** The first one around it that has a role of its own. */
    function holder(s) { for (const x of around(s)) { const r = role(x); if (r !== 'generic' && r !== 'none') return [x, r]; } return [null, null]; }
    /** The `<table>` of a cell or a row, and is it there only for the looks? */
    function tableOf(s) { for (const x of upFrom(s)) if (isHtml(x, 'table')) return x; return null; }
    const onlyLooks = (s) => written(s) === 'none';
    const pictured = (s) => { for (const c of hChildren(s.id)) if (hKind(c) === ELEMENT) { const x = el(c); if (x.ns === SVG && x.local === 'title') return blank(hText(c)) ? null : x; } return null; };
    function native(s) {
      const n = s.local;
      if (s.ns === SVG) return drawn(s);
      if (s.ns === MATHML) return n === 'math' ? 'math' : 'generic';
      if (s.ns !== HTML) return 'generic';
      switch (n) {
        case 'a': case 'area': return hAttr(s.id, 'href') === null ? 'generic' : 'link';
        case 'aside': return scopes(s) === null || given(s) ? 'complementary' : 'generic';
        case 'header': case 'footer': {
          for (const x of upFrom(s)) if (isHtml(x, 'article', 'aside', 'main', 'nav', 'section')) return `section${n}`;
          return n === 'header' ? 'banner' : 'contentinfo';
        }
        case 'section': return given(s) ? 'region' : 'generic';
        case 'form': return given(s) ? 'form' : 'generic';
        case 'img': {
          const a = hAttr(s.id, 'alt');
          if (a === '' ? !given(s, false) : a === null && !hAttr(s.id, 'src') && !hAttr(s.id, 'srcset') && !given(s)) return 'none';
          return 'image';
        }
        case 'input': {
          const t = inputType(s);
          if (t === 'checkbox' && hAttr(s.id, 'switch') !== null) return 'switch';
          if (/^(?:email|search|tel|text|url)$/.test(t) && s.self.list) return 'combobox';
          return INPUTS[t] ?? (t === 'hidden' ? 'none' : `html-input-${t}`);
        }
        case 'li': { const [x, r] = holder(s); return x !== null && LISTED.has(r) ? 'listitem' : 'generic'; }
        case 'select': return hAttr(s.id, 'multiple') !== null || s.self.size > 1 ? 'listbox' : 'combobox';
        case 'summary': return mainSummary(s) ? 'html-summary' : 'generic';
        case 'td': case 'th': case 'tr': case 'tbody': case 'thead': case 'tfoot': {
          const t = tableOf(s);
          if (t === null || onlyLooks(t)) return touches(s) && t !== null && n === 'td' ? 'cell' : 'generic';
          if (n[0] === 't' && n.length > 2) return 'rowgroup';
          if (n === 'tr') return 'row';
          const g = /^(?:tree)?grid$/.test(role(t));
          return n === 'td' ? (g ? 'gridcell' : 'cell') : headOf(s);
        }
        case 'caption': { const t = tableOf(s); return t !== null && onlyLooks(t) ? 'generic' : 'caption'; }
        default: return PLAIN[n] ?? 'generic';
      }
    }
    function headOf(s) {
      const w = lower(hAttr(s.id, 'scope') ?? '');
      if (w === 'row' || w === 'rowgroup') return 'rowheader';
      if (w === 'col' || w === 'colgroup') return 'columnheader';
      const row = s.self.parentElement;
      if (row === null) return 'columnheader';
      if (row.parentElement?.localName === 'thead') return 'columnheader';
      // (A head among cells is of its row; a row made only of heads tells what is under them.)
      return [...row.children].some((c) => c.localName === 'td') ? 'rowheader' : 'columnheader';
    }
    const SHAPES = words('circle ellipse line path polygon polyline rect use');
    function drawn(s) {
      const n = s.local;
      if (n === 'svg') return 'graphics-document';
      if (n === 'a') return svgAttr(s, 'href') === null ? (toldApart(s) ? 'group' : 'generic') : 'link';
      if (n === 'image') return pictured(s) === null && !toldApart(s) && [...s.self.children].some((c) => c.localName === 'title') ? 'none' : 'image';
      if (!toldApart(s)) return 'generic';
      return n === 'g' || n === 'text' || n === 'foreignObject' || n === 'switch' ? 'group' : n === 'use' ? 'graphics-object' : SHAPES.has(n) ? 'graphics-symbol' : 'generic';
    }
    const toldApart = (s) => pictured(s) !== null || given(s) || touches(s) || says(s, 'aria-describedby') !== null || says(s, 'aria-roledescription') !== null || [...s.self.children].some((c) => c.localName === 'desc' && !blank(c.textContent));
    /** Even when it is nothing by itself, it is something that can be moved, opened or begun with. */
    const least = (s) => s.ns === HTML && ['autofocus', 'draggable', 'popover'].some((a) => hAttr(s.id, a) !== null);
    function role(s) {
      let r = memo.roles.get(s);
      if (r !== undefined) return r;
      r = written(s) ?? groupRole(s, native(s), role);
      if ((r === 'generic' || r === 'none') && least(s) && !isHtml(s, 'img')) r = 'group';
      memo.roles.set(s, r);
      return r;
    }

    // ---- the name (AccName 1.2, "computation steps"; the letters in brackets are the steps there)

    /**
     * `seen` = where we have been; `referred` = somebody named it in `aria-labelledby`; `inner` = we come from what is around it;
     * `all` = the one that was named is hidden, so everything in it counts; `host` = whose `aria-actions` are left out.
     */
    function compute(s, c) {
      if (s.k === TEXT || s.k === CDATA) return shownAs(s);
      if (s.k !== ELEMENT || c.seen.has(s)) return '';
      // (A)
      if (!c.all && c.inner && (unseen(s) || silent(s))) return '';
      c.seen.add(s);
      const slot = isSlot(s);
      // (B)
      if (!c.referred && !slot) {
        const l = named(s, 'aria-labelledby');
        if (l.length) {
          const t = l.map((x) => compute(S(x), { seen: new Set(), referred: true, all: gone(S(x)) || quietly(S(x)) })).map(squeeze).filter((x) => x !== '').join(' ');
          for (const x of l) c.seen.add(S(x));
          if (t !== '') return t;
        }
      }
      const r = role(s);
      // (C)
      if (c.inner || (c.referred && !c.start)) { const t = worth(s, r, c); if (t !== null) return t; }
      // (D)
      const said = slot ? null : says(s, 'aria-label');
      if (said !== null) return said;
      // (E)
      const t = ownWords(s, c, r);
      if (t !== null && (!blank(t) || (isHtml(s, 'img', 'area', 'input') && hAttr(s.id, 'alt') !== null))) return t;
      // (F) – (H)
      if (c.inner || c.referred || fromInside(s, r)) {
        const t = contents(s, c);
        if (!blank(t)) return t;
        // (A space alone still keeps two words apart.)
        return tip(s, r, c) || t;
      }
      // (I)
      if (!c.inner && /^(?:alertdialog|article|dialog)$/.test(r)) { const h = headIn(s); if (h !== null && blank(hAttr(s.id, 'title') ?? '')) return compute(h, { seen: c.seen, inner: true }); }
      return tip(s, r, c);
    }
    /** A dialog or an article without a name is called after its first heading. */
    function headIn(s) { for (const x of inside(s)) if (x.k === ELEMENT && !unseen(x) && !silent(x)) { if (role(x) === 'heading') return x; const h = headIn(x); if (h !== null) return h; } return null; }
    /** A text with the big letters that the styles give it. */
    function shownAs(x) {
      const t = hData(x.id), p = shownParent(x), how = p && p.k === ELEMENT ? hStyle(p.id, 'text-transform') : null;
      switch (how) {
        case 'uppercase': return t.toUpperCase();
        case 'lowercase': return t.toLowerCase();
        case 'capitalize': return t.replace(/(^|[^\p{L}\p{N}'’])(\p{L})/gu, (m, a, b) => a + b.toUpperCase());
        default: return t;
      }
    }
    /** (A `<td>` with the role of the table itself is read, it has no name.) */
    const fromInside = (s, r) => SPOKEN.has(r) && !(isHtml(s, 'td', 'th', 'tr') && written(s) === null);
    /** A field among words counts with what is in it: "wake me at [7] o'clock". */
    function worth(s, r, c) {
      if (isHtml(s, 'input') && !/^(?:email|password|search|tel|text|url|number|range)$/.test(inputType(s)) && r !== 'combobox') return null;
      switch (r) {
        case 'textbox': case 'searchbox': case 'spinbutton': case 'slider': case 'scrollbar': case 'progressbar': case 'meter': case 'combobox': case 'listbox': break;
        default: return null;
      }
      if (c.referred && r === 'listbox' && !isHtml(s, 'select')) return null;
      if (/^(?:slider|spinbutton|scrollbar|progressbar|meter)$/.test(r)) { const v = says(s, 'aria-valuetext') ?? says(s, 'aria-valuenow'); if (v !== null) return v; }
      if (isHtml(s, 'select')) return selectedIds(s).map((id) => el(id).self.label).join(' ');
      if (isHtml(s, 'input', 'textarea')) return inputType(s) === 'password' && s.local === 'input' ? '' : s.self.value;
      if (isHtml(s, 'meter', 'progress')) return hAttr(s.id, 'value') === null ? null : String(s.self.value);
      if (r === 'listbox' || r === 'combobox') {
        const l = [], look = (x) => { for (const y of inside(x)) if (y.k === ELEMENT && !unseen(y)) { if (role(y) === 'option' && (aria(y, 'aria-selected') === 'true' || aria(y, 'aria-checked') === 'true')) l.push(y); else look(y); } };
        look(s);
        if (l.length) return l.map((x) => squeeze(compute(x, { ...c, seen: new Set(), inner: true }))).join(' ');
        return r === 'combobox' ? hText(s.id) : null;
      }
      return hText(s.id);
    }
    /** All the labels of a tree by what they are for, looked for once. */
    function labels(s) {
      const root = rootState(s);
      let l = memo.tags.get(root);
      if (l === undefined) {
        memo.tags.set(root, l = new Map());
        for (const id of hByTag(root.id, 'label')) { const x = wrap(id), c = x.control; if (c !== null) { if (l.has(S(c))) l.get(S(c)).push(S(x)); else l.set(S(c), [S(x)]); } }
      }
      return l.get(s) ?? [];
    }
    const firstKid = (s, name) => hChildren(s.id).filter((k) => hKind(k) === ELEMENT).map(el).find((x) => isHtml(x, name) && !unseen(x)) ?? null;
    /** What HTML and SVG have for it: `<label>`, `alt`, `<legend>`, `<title>`… `null` = nothing. */
    function ownWords(s, c, r) {
      const n = s.local, more = { seen: c.seen, inner: true, label: true };
      if (s.ns === SVG) { const t = pictured(s); return t === null ? null : hText(t.id); }
      if (s.ns !== HTML) return null;
      if (LABELABLE.has(n) || isFace(s)) {
        const type = n === 'input' ? inputType(s) : n;
        if (!c.label || !c.inner) {
          const l = labels(s).filter((x) => !gone(x) && !quietly(x) && !c.seen.has(x)).map((x) => squeeze(compute(x, { ...more, seen: new Set(c.seen) }))).filter((x) => x !== '').join(' ');
          if (l !== '') return l;
        }
        if (n === 'input') {
          const v = hAttr(s.id, 'value');
          if (type === 'button') return v;
          if (type === 'submit') return v ?? 'Submit';
          if (type === 'reset') return v ?? 'Reset';
          if (type === 'image') return hAttr(s.id, 'alt') ?? hAttr(s.id, 'title') ?? 'Submit Query';
        }
        return null;
      }
      switch (n) {
        case 'img': case 'area': {
          const a = hAttr(s.id, 'alt');
          if (a !== null) return a;
          const f = n === 'img' && !says(s, 'title') ? aloneIn(s) : null;
          return f === null ? null : compute(f, { seen: c.seen, inner: true });
        }
        case 'fieldset': { const l = firstKid(s, 'legend'); return l && squeeze(compute(l, more)); }
        case 'table': { const l = firstKid(s, 'caption'); return l && squeeze(compute(l, more)); }
        case 'optgroup': { const f = hChildren(s.id).find((k) => hKind(k) === ELEMENT); return f !== undefined && isHtml(el(f), 'legend') ? squeeze(compute(el(f), more)) : hAttr(s.id, 'label'); }
        case 'option': return hAttr(s.id, 'label');
        default: return null;
      }
    }
    /** The `<figcaption>` of a `<figure>` in which this picture is all there is. */
    function aloneIn(s) {
      const f = s.self.parentElement;
      if (f === null || f.localName !== 'figure') return null;
      let caption = null;
      for (const k of hChildren(S(f).id)) {
        const kind = hKind(k);
        if (kind === TEXT && !blank(hData(k))) return null;
        if (kind !== ELEMENT || k === s.id) continue;
        if (hName(k)[2] !== 'figcaption' || caption !== null) return null;
        caption = el(k);
      }
      return caption;
    }
    /** Is it written in a line of its own, apart from the words before and after it? */
    const apart = (s) => { const d = displayAt(s.id); return !/^(?:inline|contents|ruby.*|math)$/.test(d) || /^(?:absolute|fixed)$/.test(hStyle(s.id, 'position') ?? '') || /^(?:left|right)$/.test(hStyle(s.id, 'float') ?? ''); };
    function contents(s, c) {
      const left = c.inner ? c.left : new Set(named(s, 'aria-actions').map(S)), more = { seen: c.seen, inner: true, all: c.all, label: c.label, left };
      const hidden = !c.all && invisible(s), slim = s.shadow || isSlot(s);
      let t = marker(s) + pseudo(s, '::before');
      const flex = !slim && /flex|grid/.test(displayAt(s.id));
      for (const x of inside(s)) {
        if (left?.has(x)) continue;
        if (x.k !== ELEMENT) { if (!hidden) t += shownAs(x); continue; }
        if (isHtml(x, 'br')) { t += ' '; continue; }
        if (!c.all && (unseen(x) || silent(x))) continue;
        // (Words of something hidden are left out; what it shows again is there.)
        const r = compute(x, more), space = apart(x) || flex ? ' ' : '';
        t += space + r + space;
      }
      return t + pseudo(s, '::after');
    }
    function tip(s, r, c) {
      const t = hAttr(s.id, 'title');
      if (t !== null && !blank(t) && !(isHtml(s, 'img') && hAttr(s.id, 'alt') === '')) return t;
      if (s.ns === SVG) { const x = hAttrNs(s.id, XLINK, 'title'); if (x !== null) return x; }
      if (isHtml(s, 'input', 'textarea')) { const p = hAttr(s.id, 'placeholder'); if (p !== null && !blank(p)) return p; }
      if (!c.inner && /^(?:textbox|searchbox|combobox|spinbutton)$/.test(r)) return says(s, 'aria-placeholder') ?? '';
      return '';
    }

    // ---- words that the styles add: `content`, counters, the signs of lists

    /** The text of a `content` value; what is after its `/` is what is to be told instead. */
    function wordsOf(s, value, box) {
      if (value === null || value === '' || value === 'none' || value === 'normal') return '';
      let t = '', told = null;
      const add = (x) => { if (told === null) t += x; else told += x; };
      for (const m of value.matchAll(/"((?:[^"\\]|\\[^])*)"|'((?:[^'\\]|\\[^])*)'|([-\w]+)\(((?:[^()"']|"(?:[^"\\]|\\[^])*"|'(?:[^'\\]|\\[^])*')*)\)|(\/)|([^\s"'/()]+)/g)) {
        if (m[5]) { told ??= ''; continue; }
        const text = m[1] ?? m[2];
        if (text !== undefined) { add(unquote(text)); continue; }
        if (m[3] === undefined) { if (m[6] === 'open-quote') add('“'); else if (m[6] === 'close-quote') add('”'); continue; }
        const f = lower(m[3]), a = m[4].split(',').map((x) => x.trim());
        if (f === 'attr') add(hAttr(s.id, a[0].split(/\s+/)[0]) ?? (a[1] ? unquote(a[1].replace(/^["']|["']$/g, '')) : ''));
        else if (f === 'counter') add(numeral(counterAt(s, box, a[0]).at(-1) ?? 0, a[1] ?? 'decimal'));
        else if (f === 'counters') add((counterAt(s, box, a[0]).length ? counterAt(s, box, a[0]) : [0]).map((n) => numeral(n, a[2] ?? 'decimal')).join(unquote((a[1] ?? '').replace(/^["']|["']$/g, ''))));
      }
      return told === null ? t : ` ${told} `;
    }
    const unquote = (t) => t.replace(/\\(?:([0-9a-f]{1,6})\s?|\n|([^]))/gi, (m, h, c) => (h ? String.fromCodePoint(Math.min(parseInt(h, 16), 0x10FFFF) || 0xFFFD) : c ?? ''));
    function pseudo(s, box) {
      const v = hPseudoStyle(s.id, box, 'content');
      if (!v || v === 'none' || v === 'normal') return '';
      const d = hPseudoStyle(s.id, box, 'display');
      if (d === 'none' || /^(?:hidden|collapse)$/.test(hPseudoStyle(s.id, box, 'visibility') ?? '')) return '';
      const t = wordsOf(s, v, box);
      return d && d !== 'inline' && d !== 'contents' ? ` ${t} ` : t;
    }
    const SIGNS = { disc: '• ', circle: '◦ ', square: '▪ ', 'disclosure-open': '▾ ', 'disclosure-closed': '▸ ' };
    function marker(s) {
      if (displayAt(s.id) !== 'list-item' || isHtml(s, 'summary')) return '';
      const v = hPseudoStyle(s.id, '::marker', 'content');
      if (v && v !== 'normal') return `${wordsOf(s, v, '::marker')}`;
      const l = hStyle(s.id, 'list-style-type') ?? (/\bnone\b/.test(hStyle(s.id, 'list-style') ?? '') ? 'none' : usualSign(s));
      if (l === 'none' || l === '') return '';
      if (/^["']/.test(l)) return unquote(l.slice(1, -1));
      return SIGNS[l] ?? `${numeral(counterAt(s, '::marker', 'list-item').at(-1) ?? 0, l)}. `;
    }
    function usualSign(s) {
      for (let x = hParent(s.id), deep = 0, seen = null; x !== null && hKind(x) === ELEMENT; x = hParent(x)) {
        const n = hName(x)[2];
        if (n === 'ol' && seen === null) return 'decimal';
        if (n === 'ul' || n === 'menu' || n === 'ol') { seen = n; deep++; }
        if (hParent(x) === null || hKind(hParent(x)) !== ELEMENT) return deep > 2 ? 'square' : deep === 2 ? 'circle' : 'disc';
      }
      return 'disc';
    }
    function numeral(n, style) {
      const letters = (a, z) => { let t = ''; for (let x = n; x > 0; x = Math.floor((x - 1) / z)) t = String.fromCharCode(a + (x - 1) % z) + t; return t || String(n); };
      switch (style) {
        case 'none': return '';
        case 'decimal-leading-zero': return (n < 0 ? '-' : '') + String(Math.abs(n)).padStart(2, '0');
        case 'lower-alpha': case 'lower-latin': return letters(97, 26);
        case 'upper-alpha': case 'upper-latin': return letters(65, 26);
        case 'lower-greek': return n > 0 && n < 25 ? 'αβγδεζηθικλμνξοπρστυφχψω'[n - 1] : String(n);
        case 'lower-roman': case 'upper-roman': {
          if (n < 1 || n > 3999) return String(n);
          let t = '', x = n;
          for (const [v, r] of [[1000, 'm'], [900, 'cm'], [500, 'd'], [400, 'cd'], [100, 'c'], [90, 'xc'], [50, 'l'], [40, 'xl'], [10, 'x'], [9, 'ix'], [5, 'v'], [4, 'iv'], [1, 'i']]) while (x >= v) { t += r; x -= v; }
          return style[0] === 'u' ? upper(t) : t;
        }
        default: return SIGNS[style]?.trim() ?? String(n);
      }
    }
    /** The numbers of a CSS counter at this place, from outside in (CSS Lists 3, "automatic numbering"). */
    function counterAt(s, box, name) {
      const key = `${hOwner(s.id)} ${name}`;
      let l = memo.counters.get(key);
      if (l === undefined) memo.counters.set(key, l = count(docState(s), name));
      return l.get(`${s.id}${box}`) ?? [];
    }
    function count(d, name) {
      const out = new Map(), stack = [], lists = name === 'list-item';
      const pairs = (v, or) => { if (!v || v === 'none') return []; const l = v.split(/\s+/), r = []; for (let i = 0; i < l.length; i++) if (l[i] === name) r.push(/^[-+]?\d+$/.test(l[i + 1] ?? '') ? +l[i + 1] : or); return r; };
      const step = (key, deep, get, item) => {
        const reset = pairs(get('counter-reset'), 0), more = pairs(get('counter-increment'), 1), set = pairs(get('counter-set'), 0);
        if (item?.reset !== undefined && !reset.length) reset.push(item.reset);
        if (item?.step && !more.length) more.push(item.step);
        if (item?.set !== undefined && !set.length) set.push(item.set);
        const open = (v) => { while (stack.length && stack.at(-1)[0] >= deep) stack.pop(); stack.push([deep, v]); };
        for (const v of reset) open(v);
        for (const v of more) { if (!stack.length) open(0); stack.at(-1)[1] += v; }
        for (const v of set) { if (!stack.length) open(0); stack.at(-1)[1] = v; }
        out.set(key, stack.map((x) => x[1]));
      };
      const walk = (s, deep) => {
        const display = displayAt(s.id);
        if (display === 'none') return;
        let item = null;
        if (lists && s.ns === HTML) {
          const whole = (a) => { const v = hAttr(s.id, a); return v !== null && /^\s*[-+]?\d+/.test(v) ? parseInt(v, 10) : null; };
          if (s.local === 'ol' || s.local === 'ul' || s.local === 'menu') {
            const back = s.local === 'ol' && hAttr(s.id, 'reversed') !== null, n = hChildren(s.id).filter((k) => hKind(k) === ELEMENT && hName(k)[2] === 'li').length;
            item = { reset: s.local === 'ol' ? (whole('start') ?? (back ? n : 1)) + (back ? 1 : -1) : 0 };
          } else if (display === 'list-item') { const v = s.local === 'li' ? whole('value') : null, p = hParent(s.id); item = { step: p !== null && hKind(p) === ELEMENT && hName(p)[2] === 'ol' && hAttr(p, 'reversed') !== null ? -1 : 1, ...(v === null ? {} : { set: v }) }; }
        }
        step(`${s.id}`, deep, (p) => hStyle(s.id, p), item);
        out.set(`${s.id}::marker`, out.get(`${s.id}`));
        for (const box of ['::before', null, '::after']) {
          if (box === null) { for (const x of kids(s)) if (x.k === ELEMENT) walk(x, deep + 1); } else if (hPseudoStyle(s.id, box, 'content')) step(`${s.id}${box}`, deep + 1, (p) => hPseudoStyle(s.id, box, p));
        }
        while (stack.length && stack.at(-1)[0] > deep) stack.pop();
      };
      const r = d.self.documentElement;
      if (r !== null) walk(S(r), 0);
      return out;
    }

    // ---- the description, the states

    const nameOf = (s) => squeeze(compute(s, { seen: new Set(), start: true }));
    function describe(s, name) {
      const l = named(s, 'aria-describedby');
      if (l.length) return squeeze(l.map((x) => squeeze(compute(S(x), { seen: new Set(), referred: true, all: gone(S(x)) || quietly(S(x)) }))).join(' '));
      const said = says(s, 'aria-description');
      if (said !== null) return squeeze(said);
      const t = squeeze(hAttr(s.id, 'title') ?? (s.ns === SVG ? [...s.self.children].find((c) => c.localName === 'desc')?.textContent : '') ?? '');
      return t !== name ? t : '';
    }
    const OPENED = words('application button checkbox columnheader combobox gridcell link listbox menuitem menuitemcheckbox menuitemradio row rowheader switch tab treeitem');
    const LEVELLED = words('heading treeitem row listitem comment');
    function states(s, r) {
      const l = {}, html = s.ns === HTML, put = (k, v) => { if (v !== null && v !== undefined && v !== '') l[k] = String(v); };
      const yes = (k, a, own) => { const v = aria(s, a); if (own) l[k] = 'true'; else if (v === 'true' || (v === 'false' && !/^(?:disabled|readonly|required|busy|modal|multiselectable|multiline)$/.test(k))) l[k] = v; };
      const box = isHtml(s, 'input') ? inputType(s) : '';
      if (/^(?:checkbox|radio|switch|menuitemcheckbox|menuitemradio)$/.test(r) || (aria(s, 'aria-checked') !== null && /^(?:option|treeitem)$/.test(r))) {
        const v = lower(aria(s, 'aria-checked') ?? '');
        l.checked = box === 'checkbox' || box === 'radio' ? (box === 'checkbox' && s.self.indeterminate ? 'mixed' : String(s.self.checked)) : v === 'true' || (v === 'mixed' && /checkbox$/.test(r)) ? v : 'false';
      }
      if (r === 'button') { const v = lower(aria(s, 'aria-pressed') ?? ''); if (v === 'true' || v === 'false' || v === 'mixed') l.pressed = v; }
      if (isHtml(s, 'option')) l.selected = String(s.self.selected);
      else if (/^(?:option|tab|treeitem|gridcell|row|columnheader|rowheader)$/.test(r)) { const v = aria(s, 'aria-selected'); if (v === 'true' || v === 'false') l.selected = v; }
      if (html && s.local === 'summary' && mainSummary(s)) l.expanded = String(s.self.parentElement.open);
      else if (html && hAttr(s.id, 'popovertarget') !== null && elementRef(s, 'popovertarget')) l.expanded = String(!!S(elementRef(s, 'popovertarget')).pop);
      else if (OPENED.has(r)) { const v = aria(s, 'aria-expanded'); if (v === 'true' || v === 'false') l.expanded = v; else if (isHtml(s, 'select') && r === 'combobox') l.expanded = 'false'; }
      let off = isDisabled(s) || (html && /^(?:option|optgroup|fieldset)$/.test(s.local) && hMatches(s.id, ':disabled')) || (isHtml(s, 'option') && selectOf(s) && isDisabled(selectOf(s))) || aria(s, 'aria-disabled') === 'true';
      if (!off && touches(s)) for (const x of around(s)) if (aria(x, 'aria-disabled') === 'true') { off = true; break; }
      if (off) l.disabled = 'true';
      const field = isHtml(s, 'input', 'textarea', 'select');
      yes('readonly', 'aria-readonly', isHtml(s, 'input', 'textarea') && s.self.readOnly);
      yes('required', 'aria-required', field && s.self.required);
      { const v = aria(s, 'aria-invalid'); if (v !== null && v !== '' && v !== 'false') l.invalid = v === 'grammar' || v === 'spelling' ? v : 'true'; }
      if (html && /^h[1-6]$/.test(s.local) && r === 'heading') l.level = /^[1-9]\d*$/.test(aria(s, 'aria-level') ?? '') ? aria(s, 'aria-level') : s.local[1];
      else if (LEVELLED.has(r)) { const v = aria(s, 'aria-level'); if (/^[1-9]\d*$/.test(v ?? '')) l.level = v; else if (r === 'heading') l.level = '2'; else if (r === 'listitem' || r === 'treeitem') { let n = 0; const of = r === 'listitem' ? 'list' : 'treeitem'; for (const x of around(s)) if (role(x) === of) n++; l.level = String(of === 'list' ? Math.max(n, 1) : n + 1); } }
      if (/^(?:slider|spinbutton|scrollbar|progressbar|meter|separator)$/.test(r)) {
        const own = isHtml(s, 'input', 'progress', 'meter');
        put('valuenow', own ? (s.local === 'progress' && hAttr(s.id, 'value') === null ? null : s.self.value) : says(s, 'aria-valuenow'));
        put('valuemin', own ? (s.local === 'progress' ? 0 : s.self.min) : says(s, 'aria-valuemin'));
        put('valuemax', own ? s.self.max : says(s, 'aria-valuemax'));
        put('valuetext', says(s, 'aria-valuetext'));
      } else if (box !== 'password' && isHtml(s, 'input', 'textarea') && !/^(?:button|checkbox|radio|submit|reset|image|hidden)$/.test(box)) put('value', s.self.value);
      else if (isHtml(s, 'select')) put('value', selectedIds(s).map((id) => el(id).self.label).join(', '));
      else if (/^(?:textbox|searchbox|combobox)$/.test(r)) put('value', hText(s.id));
      if (isHtml(s, 'input') && box === 'password') l.protected = 'true';
      put('placeholder', isHtml(s, 'input', 'textarea') ? hAttr(s.id, 'placeholder') ?? says(s, 'aria-placeholder') : says(s, 'aria-placeholder'));
      { const p = aria(s, 'aria-posinset'), n = aria(s, 'aria-setsize'); if (p !== null || n !== null) { put('posinset', p); put('setsize', n); } else if (/^(?:listitem|option|tab|menuitem|menuitemradio|menuitemcheckbox|treeitem|radio)$/.test(r)) placeAmong(s, r, l); }
      { const v = lower(aria(s, 'aria-haspopup') ?? ''); if (/^(?:true|menu|listbox|tree|grid|dialog)$/.test(v)) l.haspopup = v === 'true' ? 'menu' : v; else if (isHtml(s, 'select') && r === 'combobox') l.haspopup = 'listbox'; }
      yes('multiselectable', 'aria-multiselectable', isHtml(s, 'select') && hAttr(s.id, 'multiple') !== null);
      yes('multiline', 'aria-multiline', isHtml(s, 'textarea'));
      yes('modal', 'aria-modal', s.modal === true);
      yes('busy', 'aria-busy', false);
      { const v = lower(aria(s, 'aria-orientation') ?? ''); if (v === 'horizontal' || v === 'vertical') l.orientation = v; }
      { const v = lower(aria(s, 'aria-current') ?? ''); if (v !== '' && v !== 'false') l.current = /^(?:page|step|location|date|time)$/.test(v) ? v : 'true'; }
      { const v = lower(aria(s, 'aria-live') ?? ''), w = /^(?:off|polite|assertive)$/.test(v) ? v : LIVE[r]; if (w && w !== 'off') { l.live = w; if (aria(s, 'aria-atomic') === 'true' || (aria(s, 'aria-atomic') === null && (r === 'alert' || r === 'status'))) l.atomic = 'true'; } }
      for (const k of ['roledescription', 'keyshortcuts', 'braillelabel', 'brailleroledescription', 'colcount', 'rowcount', 'colindex', 'rowindex', 'colspan', 'rowspan', 'sort', 'autocomplete']) { const v = says(s, `aria-${k}`); if (v !== null && v !== 'none') l[k] = v; }
      if (isHtml(s, 'td', 'th')) { if (s.self.colSpan > 1) l.colspan ??= String(s.self.colSpan); if (s.self.rowSpan > 1) l.rowspan ??= String(s.self.rowSpan); }
      if (r === 'link' && s.self.href !== undefined) put('url', typeof s.self.href === 'string' ? s.self.href : svgAttr(s, 'href'));
      if (touches(s)) { l.focusable = 'true'; if (docState(s).self.activeElement === s.self) l.focused = 'true'; }
      const a = s.self.accessKeyLabel;
      if (a) l.keyshortcuts ??= a;
      return l;
    }
    const LIVE = { alert: 'assertive', status: 'polite', log: 'polite' };
    /** "3 of 7": among those of its kind, in what holds them. */
    function placeAmong(s, r, l) {
      let group;
      if (r === 'radio' && isHtml(s, 'input')) { const n = hAttr(s.id, 'name'); if (!n) return; group = hByTag(rootState(s).id, 'input').map(el).filter((x) => inputType(x) === 'radio' && hAttr(x.id, 'name') === n && x.self.form === s.self.form && !gone(x)); } else if (isHtml(s, 'option')) { const p = selectOf(s); if (!p) return; group = optionsOf(p).map(el); } else {
        const [p] = holder(s);
        if (p === null) return;
        // (Lists of thousands: what holds them is counted once.)
        let placed = memo.placed;
        if (placed === null || placed.of !== p || placed.r !== r) {
          placed = memo.placed = { of: p, r, l: new Map() };
          const look = (x) => { for (const y of inside(x)) if (y.k === ELEMENT && !unseen(y) && !silent(y)) { const q = role(y); if (q === r || (r.startsWith('menuitem') && q.startsWith('menuitem'))) placed.l.set(y, placed.l.size + 1); else if (q === 'generic' || q === 'none') look(y); } };
          look(p);
        }
        const i = placed.l.get(s);
        if (i !== undefined) { l.posinset = String(i); l.setsize = String(placed.l.size); }
        return;
      }
      const i = group.indexOf(s);
      if (i >= 0) { l.posinset = String(i + 1); l.setsize = String(group.length); }
    }

    // ---- the tree that is told

    /** Nothing but a box: what is in it is told as if it were not there. */
    function passed(s, r) {
      if (r !== 'generic' && r !== 'none') return false;
      if (r === 'none') return true;
      return !touches(s) && says(s, 'aria-label') === null && !named(s, 'aria-labelledby').length && blank(hAttr(s.id, 'title') ?? '') && says(s, 'aria-roledescription') === null && !named(s, 'aria-describedby').length && says(s, 'aria-description') === null && !/^(?:polite|assertive)$/.test(aria(s, 'aria-live') ?? '');
    }
    /** A `<label>` that only says the name of a box to tick: it would be heard twice. */
    function onlyNames(s) {
      if (!isHtml(s, 'label')) return false;
      const c = s.self.control;
      return c !== null && S(c).local === 'input' && /^(?:checkbox|radio)$/.test(inputType(S(c))) && says(S(c), 'aria-label') === null && !named(S(c), 'aria-labelledby').length;
    }
    /** What is told inside it, next after next. (Text is told too, by its own number.) */
    function children(s) {
      const out = [], lean = WHOLE.has(role(s));
      // (`mute`: the words are those of a box that says them itself.)
      const look = (x, dark, mute) => {
        for (const y of inside(x)) {
          if (y.k !== ELEMENT) { if (!dark && !lean && !mute && !blank(hData(y.id))) out.push(y); continue; }
          if (unseen(y) || silent(y)) continue;
          const still = mute || onlyNames(y), r = role(y);
          if (still && !(passed(y, r) || r === 'html-label') && (r === 'link' || touches(y))) { out.push(y); continue; }
          if (still || passed(y, r) || (lean && !touches(y))) look(y, invisible(y), still); else if (invisible(y)) look(y, true, still); else out.push(y);
        }
      };
      if (s.k === DOCUMENT) { const r = s.self.documentElement; return r === null ? [] : [S(r)]; }
      if (isHtml(s, 'iframe', 'frame') && s.frame && !S(s.frame).dead) { const d = S(S(s.frame).api.document).self.documentElement; return d === null ? [] : [S(d)]; }
      if (isHtml(s, 'input', 'textarea', 'img', 'audio', 'video', 'iframe', 'meter', 'progress', 'object', 'embed')) return [];
      if (isHtml(s, 'select')) return optionsAndGroups(s);
      look(s, invisible(s));
      return out;
    }
    const optionsAndGroups = (s) => hChildren(s.id).filter((k) => hKind(k) === ELEMENT).map(el).filter((x) => isHtml(x, 'option', 'optgroup') && !unseen(x));
    function parent(s) {
      for (let x = outside(s); x; x = outside(x)) if (x.k === ELEMENT && !passed(x, role(x)) && !invisible(x)) return x;
      const f = X.framed ? frameOf(docState(s)) : null;
      return f && f.k === ELEMENT ? f : null;
    }
    /** Everything about one: { id, role, name, description, states, parent, children }; `null` = it is not told. */
    function tell(s, inner = true) {
      if (s.k !== ELEMENT) return s.k === TEXT || s.k === CDATA ? { id: s.id, role: 'text', name: squeeze(hData(s.id)), description: '', states: {}, children: [] } : null;
      const r = role(s), n = nameOf(s);
      return { id: s.id, role: r, name: n, description: describe(s, n), states: states(s, r), children: inner ? children(s).map((x) => x.id) : [] };
    }
    // ---- what changes by itself (`aria-live`)

    /** The texts in it, by their numbers. */
    function texts(s, out = new Map()) {
      for (const x of inside(s)) {
        if (x.k !== ELEMENT) { if (!blank(hData(x.id))) out.set(x.id, squeeze(hData(x.id))); continue; }
        if (unseen(x) || silent(x)) continue;
        if (isHtml(x, 'img') || WHOLE.has(role(x))) { const n = nameOf(x); if (n !== '') out.set(x.id, n); } else texts(x, out);
      }
      return out;
    }
    const regions = new Map();
    let told = -1, begun = false;
    /** What has to be said since the last time: [text, at once?]… */
    function news() {
      const out = [];
      if (told === X.version) return out;
      told = X.version;
      begin();
      const here = new Set();
      for (const w of X.windows) {
        if (S(w).dead) continue;
        for (const id of hQuery(S(S(w).api.document).id, '[aria-live], [role], output', false)) {
          const s = el(id), v = lower(aria(s, 'aria-live') ?? ''), how = /^(?:off|polite|assertive)$/.test(v) ? v : LIVE[role(s)];
          if (!how || how === 'off' || hushed(s)) continue;
          here.add(s);
          const was = regions.get(s), now = texts(s);
          // (While it is being changed, it waits.)
          if (aria(s, 'aria-busy') === 'true') continue;
          regions.set(s, now);
          if (was === undefined && (!begun || role(s) !== 'alert')) continue;
          const fresh = [...now].filter(([k, t]) => was?.get(k) !== t);
          if (fresh.length === 0) continue;
          const whole = aria(s, 'aria-atomic') ?? (/^(?:alert|status)$/.test(role(s)) ? 'true' : 'false');
          out.push([(whole === 'true' ? [nameOf(s), ...now.values()] : fresh.map((x) => x[1])).filter((t) => t !== '').join(' '), how === 'assertive']);
        }
      }
      for (const s of regions.keys()) if (!here.has(s)) regions.delete(s);
      begun = true;
      return out;
    }
    return {
      news, begin,
      role: (s) => (connected(s) ? role(s) : ''), name: nameOf, tell, parent, hushed: (s) => hushed(s) || (s.k === ELEMENT && passed(s, role(s))), children,
    };
  }
})();

// ---- what the page engine asks (`Page::heard`)

/** One line for each: number, parent, role, name, description, states, children; the parts are divided by signs that no text has. */
function tellAll(from, deep) {
  const h = heard(), out = [], clean = (t) => t.replace(/[\0-\x08\x0E-\x1F]/g, ' ');
  const walk = (s, up) => {
    const t = h.tell(s);
    if (t === null) return;
    out.push([t.id, up ?? '', t.role, clean(t.name), clean(t.description), Object.entries(t.states).flat().map(clean).join('\x03'), t.children.join(' ')].join('\x02'));
    if (deep && t.role !== 'text') for (const id of t.children) walk(S(wrap(id)), t.id);
  };
  h.begin();
  const s = from === null ? S(S(document).self.documentElement) : S(wrap(from));
  if (s.k !== ELEMENT && s.k !== TEXT) return '';
  if (from !== null && h.hushed(s)) return '';
  walk(s, from === null ? null : h.parent(s)?.id ?? null);
  return out.join('\x01');
}
if (!frame) {
  hOn('heard', (node, deep) => tellAll(node, deep));
  hOn('news', () => {
    const said = X.toSay ?? [];
    X.toSay = [];
    return [...said, ...heard().news()].map(([t, now]) => (now ? '!' : ' ') + t.replace(/[\0-\x08\x0E-\x1F]/g, ' ')).join('\x01');
  });
}
/** `ariaNotify`: words of the page for the listener, with nothing to be seen. (Nobody listens: nothing is kept.) */
const ariaNotifies = (C) => member(C, {
  ariaNotify(announcement, options = undefined) {
    if (!branded(this)) illegal();
    if (arguments.length < 1) few(1, arguments.length);
    const t = str(announcement), p = dict(options).priority, w = p === undefined ? 'normal' : str(p);
    if (w !== 'normal' && w !== 'high') throw new TypeError(`'${w}' is not a priority`);
    if (X.toSay && X.toSay.length < 100 && !blankText(t)) X.toSay.push([t.trim(), w === 'high']);
  },
});
const blankText = (t) => /^[\t\n\f\r ]*$/.test(t);
ariaNotifies(Element);
ariaNotifies(Document);
/** For our test runner: as WebDriver shows it. */
function heardForTests(x, deep) {
  if (deep === true) return tellAll(null, true).split('\x01').map((l) => { const [id, , role, label, description, states] = l.split('\x02'), o = { id: `n${id}`, role, label, description }, k = states.split('\x03'); for (let i = 0; i + 1 < k.length; i += 2) o[k[i]] = k[i + 1]; return o; });
  const s = S(typeof x === 'string' ? wrap(+x.slice(1)) : x), h = heard();
  if (!connected(s)) return { role: '', label: '', children: [] };
  h.begin();
  const t = h.tell(s), up = h.parent(s);
  return { ...t.states, accessibilityId: `n${t.id}`, parent: up ? `n${up.id}` : null, role: t.role, label: t.name, description: t.description, children: t.children.map((id) => `n${id}`) };
}
