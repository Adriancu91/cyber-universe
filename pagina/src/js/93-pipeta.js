// The eyedropper (WICG EyeDropper API): a colour taken from anywhere on the screen, when the page engine offers it
// (`Pagina::has_eyedropper`). One is open at a time, in the whole browser; the answer comes later (`Page::colour_picked`).

if (secureOnly && !frame?.worker && hFull('dropper', 0) === true) {
  class EyeDropper {
    constructor() { brand(this, {}); }
    open(options = undefined) {
      return new Promise((ok, no) => {
        S(this);
        const d = dict(options), signal = d.signal;
        if (signal !== undefined && !(branded(signal) && Array.isArray(S(signal).algorithms))) throw new TypeError('`signal` is not an AbortSignal');
        if (!userActive()) fail('NotAllowedError', 'The eyedropper opens only after the person does something');
        if (X.dropperOpen) fail('InvalidStateError', 'An eyedropper is open already');
        if (signal?.aborted) { no(signal.reason); return; }
        const id = (X.dropperNext = (X.dropperNext ?? 0) + 1);
        const e = { id, ok, no, gaveUp: () => new DOMException('The person gave up', 'AbortError') };
        if (hFull('dropper', 1, id) !== true) fail('OperationError', 'The eyedropper cannot be opened now');
        X.dropperOpen = e;
        const close = (why) => { if (X.dropperOpen !== e) return; X.dropperOpen = null; hFull('dropper', 2, id); no(why); };
        if (signal !== undefined) addAbort(S(signal), () => close(signal.reason));
        S(win).ending.add(() => close(e.gaveUp()));
      });
    }
  }
  idl(EyeDropper);
}
if (!frame) {
  hOn('dropper', (id, hex) => {
    const e = X.dropperOpen;
    if (!e || e.id !== id) return;
    X.dropperOpen = null;
    if (hex === null) e.no(e.gaveUp()); else e.ok({ sRGBHex: hex });
  });
}
