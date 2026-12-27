// The fonts of the computer (WICG Local Font Access): `queryLocalFonts()` and `FontData`, when the page engine offers them
// (`Pagina::has_local_fonts`). The person allows it ("local-fonts"); the Permissions Policy "local-fonts" is 'self' by default.

if (secureOnly && !frame?.worker && hFull('fonts', 0) === true) {
  class FontData {
    constructor() { illegal(); }
    get postscriptName() { return S(this).ps; }
    get fullName() { return S(this).full; }
    get family() { return S(this).family; }
    get style() { return S(this).style; }
    async blob() {
      const s = S(this);
      await new Promise((ok) => addTimer(ok, 0, false, []));
      const b = hFull('fonts', 2, s.ps);
      if (b === null) fail('NotFoundError', 'The font is not on the computer any more');
      return brand(oCreate(Blob.prototype), { blob: true, bytes: new Uint8Array(b), type: 'application/octet-stream' });
    }
  }
  idl(FontData);
  const fontData = (ps, full, family, style) => brand(oCreate(FontData.prototype), { ps, full, family, style });
  const query = {
    async queryLocalFonts(options = undefined) {
      const d = dict(options), wanted = d.postscriptNames === undefined ? null : new Set(Array.from(d.postscriptNames, str));
      if (!livesNow()) fail('InvalidStateError', 'The page is gone');
      const doc = S(document);
      if (originOf(doc).startsWith('null:')) fail('SecurityError', 'A page without an origin may not see the fonts');
      if (!permits(doc, 'local-fonts')) fail('SecurityError', 'This page may not see the fonts of the computer');
      let state = permissionState('local-fonts');
      if (state === 'prompt') {
        if (!userActive()) fail('SecurityError', 'The fonts are shown only after the person does something');
        state = await askPermission('local-fonts');
      }
      // (When the person has not said yes, browsers give an empty list; the draft says NotAllowedError. We do as they do.)
      const list = state === 'granted' ? hFull('fonts', 1) ?? [] : [], out = [];
      for (let i = 0; i + 3 < list.length; i += 4) if (wanted === null || wanted.has(list[i])) out.push(fontData(list[i], list[i + 1], list[i + 2], list[i + 3]));
      out.sort((a, b) => { const x = S(a).ps, y = S(b).ps; return x < y ? -1 : x > y ? 1 : 0; });
      await new Promise((ok) => addTimer(ok, 0, false, []));
      return out;
    },
  };
  oDefine(win, 'queryLocalFonts', { value: query.queryLocalFonts, writable: true, enumerable: true, configurable: true });
}
