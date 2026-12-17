// [CEReactions]: the callbacks of custom elements run when the DOM operation that caused them ends. Every operation that
// may cause them is wrapped here, at the first definition: most pages never need it.

let reactionsReady = false;
function installReactions() {
  if (reactionsReady) return;
  reactionsReady = true;
  const wrapOne = (f, kind, k) => {
    const w = {
      [k](...a) {
        const mine = [];
        X.reactions.push(mine);
        try { return rApply(f, this, a); } finally { endReactions(mine); }
      },
    }[k];
    oDefine(w, 'name', { value: f.name, configurable: true });
    oDefine(w, 'length', { value: f.length, configurable: true });
    return w;
  };
  /** Functions by name and, with `setters`, everything that can be assigned (not the `on…` handlers). */
  const react = (C, names, setters) => {
    const p = C.prototype;
    for (const k of names) { const d = oGetDesc(p, k); if (!d) continue; if (typeof d.value === 'function') d.value = wrapOne(d.value, 'call', k); if (d.set) d.set = wrapOne(d.set, 'set', k); oDefine(p, k, d); }
    if (setters) for (const k of oNames(p)) { const d = oGetDesc(p, k); if (d.set && d.configurable && !k.startsWith('on') && !names.includes(k)) { d.set = wrapOne(d.set, 'set', k); oDefine(p, k, d); } }
  };
  const PARENT = ['prepend', 'append', 'replaceChildren', 'moveBefore'], CHILD = ['before', 'after', 'replaceWith', 'remove'];
  react(Node, ['nodeValue', 'textContent', 'normalize', 'cloneNode', 'insertBefore', 'appendChild', 'replaceChild', 'removeChild']);
  react(CharacterData, [...CHILD, ...CLEAN_NAMES]);
  react(DocumentType, CHILD);
  react(Element, [...PARENT, ...CHILD, 'setAttribute', 'setAttributeNS', 'removeAttribute', 'removeAttributeNS', 'toggleAttribute', 'setAttributeNode', 'setAttributeNodeNS', 'removeAttributeNode', 'insertAdjacentElement', 'insertAdjacentHTML', 'insertAdjacentText', ...CLEAN_NAMES], true);
  react(win.DocumentFragment, PARENT);
  react(ShadowRoot, ['innerHTML', ...CLEAN_NAMES]);
  react(Document, [...PARENT, 'importNode', 'adoptNode', 'open', 'close', 'write', 'writeln', 'execCommand'], true);
  react(Attr, ['value', 'nodeValue', 'textContent']);
  react(NamedNodeMap, ['setNamedItem', 'setNamedItemNS', 'removeNamedItem', 'removeNamedItemNS']);
  react(DOMTokenList, ['add', 'remove', 'toggle', 'replace', 'value']);
  react(CSSStyleDeclaration, ['setProperty', 'removeProperty'], true);
  react(Range, ['deleteContents', 'extractContents', 'cloneContents', 'insertNode', 'surroundContents', 'createContextualFragment']);
  react(CustomElementRegistry, ['upgrade']);
  react(HTMLOptionsCollection, ['add', 'remove', 'length', 'selectedIndex']);
  react(HTMLElement, [], true);
  const METHODS = ['add', 'remove', 'reset', 'createCaption', 'deleteCaption', 'createTHead', 'deleteTHead', 'createTFoot', 'deleteTFoot', 'createTBody', 'insertRow', 'deleteRow', 'insertCell', 'deleteCell', 'show', 'showModal', 'close', 'setCustomValidity', 'click'];
  for (const C of new Set([...Object.values(htmlClasses), win.HTMLMediaElement])) if (C !== HTMLElement) react(C, METHODS, true);
  for (const h of [datasetHandler, styleHandler]) for (const k of ['set', 'deleteProperty', 'defineProperty']) if (h[k]) h[k] = wrapOne(h[k], 'call', k);
}

// (The last step of 64-incredere.js: by now all the places are there.)
placesReady = true;
if (X.trusting) installTrust();
