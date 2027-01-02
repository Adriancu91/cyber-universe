// The base of the prelude: the page's functions, platform objects (Web IDL), DOMException.
//
// The prelude runs once in every realm (the page and each of its frames). `X` is what all of them share: the node
// wrappers, the queues. `frame` says which frame this realm is for (null = the page itself).

const win = globalThis;
const nativeNames = frame?.worker ? win.Object.getOwnPropertyNames(win).filter((k) => k !== 'print') : null;
// The page may change its globals later; the prelude keeps the original ones.
const {
  Object, Array, Map, Set, Math, JSON, Promise, Reflect, Proxy, Symbol, String, Number, Date, WeakRef, TypeError: PlainTypeError, SyntaxError, RangeError: PlainRangeError, EvalError, Error, Function, Uint8Array, RegExp,
  ArrayBuffer, BigInt, parseInt, parseFloat,
} = win;
const runText = win.eval;
// (The errors made here say where the page has asked: `toldText`. They are the plain ones of the engine.)
function TypeError(message) { return new PlainTypeError(toldText(message)); }
function RangeError(message) { return new PlainRangeError(toldText(message)); }
TypeError.prototype = PlainTypeError.prototype; RangeError.prototype = PlainRangeError.prototype;
// (The engine's own.)
delete win.print;
const { tail, checkpoint, among, peek, weakly, collectSoon, lazy: lazyNames } = newRealm;
X ??= {
  /* What transitions and animations of style sheets move now (89-miscari.js): */ moving: new Set(),
  /* Clocks of SVG pictures that have animations: */ clocks: new Set(), animates: false,
  /* Declarative shadow roots that the parser is still filling: [template, shadow root]. */ declared: [],
  /* Elements that are custom ones only by a name given to `createElement`: */ hiddenIs: false,
  wrappers: [], /* Listeners added so far: */ added: 0, /* A document here has a policy (CSP): */ policed: false, facts: [null], compiling: false, /* How often something got the focus; the tab that has it (null = the first one): */ focusCount: 0, focusTab: null, /* What the user does now is being told to the page: { at: since when }: */ input: null, version: 0, attrs: 0, liveRanges: [], liveIterators: [], rangePurge: 64, observing: 0, notifyQueued: false, pending: new Set(), signalSlots: [], serial: 0, shadowsUsed: false,
  /* Selections with an end in a shadow tree: they follow what leaves the page (50-intervale.js). */ deepPicks: new Set(),
  /* There is a <selectedcontent> somewhere: */ mirrors: false, copying: false, linesDue: new Set(),
  customElementsUsed: false, timers: new Map(), scrolling: new Map(), plan: [], timerId: 0, nesting: 0, reporting: false, byUser: false, /* When the user last pressed something: */ pressedAt: -Infinity, storage: new Map(), windows: [], /* Tabs opened by scripts: */ tabs: [], tabId: 0, /* The sites of the windows, by origin: */ siteNumbers: new Map(), channels: [], sockets: new Map(), construction: [], /* (They wait for their `load` event even if nobody holds them.) */ imagesLoading: new Set(), reflected: new Map(), reactions: [], backup: [], faces: new Set(), facesDirty: false,
  /* What takes long (91-lungi.js): */ slow: { scripts: [], inputs: [], count: 0, asked: Infinity, look: 0, settled: null, timer: 0, shown: null, hidden: null }, frameNow: undefined,
  makers: new Map(), mainMaker: null, framed: false, /* There are registries of custom elements besides those of the windows: */ scopedUsed: false, /* Scripts of other sites, whose errors are not shown to the page: */ muted: new Set(), /* Rejected promises that a page was told about: */ told: new WeakSet(), /* HTML streams that wait for a script: script → stream: */ streamed: undefined, /* Scripts that wait for their turn (nobody else may hold them): */ scripts: new Set(), /* Frames whose page has not come yet, by number: */ frames: new Map(), frameId: 0, /* The element that has caught the mouse: */ lock: null, /* Events of the whole screen that wait for the next frame: */ fullEvents: [], early: undefined, /* Scrolls that can be seen, under way: */ gliding: new Map(), /* Mouse and fingers: */ pointers: undefined, pointedAt: [], pointedGone: null, running: win, depth: 0, focused: null, blobs: new Map(), requests: new Map(), requestId: 0,
};
// What the standards show on the global object of every worker (97-lucratori.js keeps only these, and what is its own): read
// once for all realms (first by the page itself, which lives as long as they do). `lazy` makes no other name there.
const WORKER_GLOBALS = X.workerGlobals ??= new Set(`AbortController AbortSignal Blob BroadcastChannel ByteLengthQueuingStrategy CloseEvent CompressionStream CountQueuingStrategy Crypto CryptoKey CustomEvent DOMException DOMMatrix DOMMatrixReadOnly DOMPoint DOMPointReadOnly DOMQuad
    DOMRect DOMRectReadOnly CanvasGradient CanvasPattern ImageBitmap ImageBitmapRenderingContext ImageData OffscreenCanvas OffscreenCanvasRenderingContext2D Path2D TextMetrics createImageBitmap DOMStringList DecompressionStream AudioData AudioDecoder AudioEncoder EncodedAudioChunk EncodedVideoChunk VideoDecoder VideoEncoder VideoFrame VideoColorSpace ErrorEvent Event EventSource EventTarget File FileList FileReader FormData Headers IDBCursor IDBCursorWithValue IDBDatabase IDBFactory IDBIndex IDBKeyRange IDBObjectStore IDBOpenDBRequest IDBRecord IDBRequest
    IDBTransaction IDBVersionChangeEvent Lock LockManager MessageChannel MessageEvent MessagePort Origin Performance PerformanceEntry PerformanceMark PerformanceMeasure PerformanceObserver PerformanceObserverEntryList PerformanceResourceTiming PerformanceServerTiming PerformanceResourceTiming Permissions PermissionStatus ProgressEvent PromiseRejectionEvent
    Cache CacheStorage caches ServiceWorker ServiceWorkerRegistration ServiceWorkerContainer NavigationPreloadManager QuotaExceededError SecurityPolicyViolationEvent ReportingObserver ReadableByteStreamController ReadableStream ReadableStreamBYOBReader ReadableStreamBYOBRequest ReadableStreamDefaultController ReadableStreamDefaultReader Request Response Scheduler SubtleCrypto TrustedHTML TrustedScript TrustedScriptURL TrustedTypePolicy TrustedTypePolicyFactory trustedTypes TextDecoder TextDecoderStream TextEncoder TextEncoderStream
    TransformStream TransformStreamDefaultController URL URLPattern URLSearchParams WebSocket WorkerGlobalScope WorkerLocation WorkerNavigator WritableStream WritableStreamDefaultController WritableStreamDefaultWriter XMLHttpRequest XMLHttpRequestEventTarget XMLHttpRequestUpload Worker
    atob btoa clearInterval clearTimeout console crossOriginIsolated crossOriginEmbedderPolicy StorageManager Notification TaskController TaskSignal TaskPriorityChangeEvent crypto fetch indexedDB isSecureContext origin performance queueMicrotask reportError scheduler self setInterval setTimeout structuredClone Intl`.split(/\s+/));

const {
  kind: hKind, parent: hParent, first: hFirst, last: hLast, next: hNext, prev: hPrev, owner: hOwner, name: hName, data: hData, setData: hSetData,
  ids: hIds, create: hCreate, newDoc: hNewDoc, insert: hInsert, remove: hRemove, adopt: hAdopt, attr: hAttr, attrNs: hAttrNs, attrs: hAttrs,
  setAttr: hSetAttr, removeAttr: hRemoveAttr, query: hQuery, matches: hMatches, byTag: hByTag, byClass: hByClass, byAttr: hByAttr,
  contains: hContains, order: hOrder, text: hText, content: hContent, shadow: hShadow, parseFragment: hParseFragment, parseDoc: hParseDoc,
  children: hChildren, kids: hKids, firstByAttr: hFirstByAttr, named: hNamed, childCount: hChildCount, log: hLog, now: hNow, work: hWork, url: hUrl, resolve: hResolve, index: hIndex, on: hOn, isHtml: hIsHtml,
  quirks: hQuirks, html: hHtml, xml: hXml, validName: hValidName, pseudoAttrs: hPseudoAttrs, rects: hRects, style: hStyle, viewport: hPageView, scroll: hScroll,
  setScroll: hSetScroll, rootOf: hRootOf, elements: hElements, loadText: hLoadText, hit: hHit, byTags: hByTags, watch: hWatch, target: hTarget, urlParse: hUrlParse, urlSet: hUrlSet, utf8: hUtf8, decode: hDecode, decodePart: hDecodePart, encodeText: hEncodeText, pageEncoding: hPageEncoding, began: hBegan,
  encoding: hEncoding, percentDecode: hPercentDecode, percentBytes: hPercentBytes, blobKeep: hBlobKeep, blobDrop: hBlobDrop, hash: hHash, crypto: hCrypto, pack: hPack, request: hRequest, cancel: hCancel, requestNow: hRequestNow, stored: hStored, store: hStore, cookies: hCookies, setCookie: hSetCookie, navigate: hNavigate,
  mediaTexts: hMediaTexts, containerText: hContainerText, mediaMatches: hMediaMatches, motion: hMotion, motionStyle: hMotionStyle, animatedPseudo: hAnimatedPseudo, formOf: hFormOf, place: hPlace, pour: hPour, setText: hSetText, putAttr: hPutAttr, up: hUp, active: hActive, clone: hClone, size: hSize, light: hLight, htmlShadow: hHtmlShadow, write: hWrite, customName: hCustomName, madeCustom: hMadeCustom, doubled: hDoubled, moduleUrl: hModuleUrl, openDoc: hOpenDoc, closeDoc: hCloseDoc, custom: hCustom, closest: hClosest, tokens: hTokens,
  historyChanged: hHistoryChanged, historyGo: hHistoryGo, historyOthers: hHistoryOthers, random: hRandom, sheet: hSheet, sheetText: hSheetText, image: hImage, getAttr: hGetAttr, inHtml: hInHtml, leaf: hLeaf,
  script: hScript, frame: hFrame, worker: hWorker, stopDoc: hStopDoc, endDoc: hEndDoc, told: hTold, marked: hMarked, topLayer: hTopLayer, full: hFull, hitIn: hHitIn, textRects: hTextRects, scrollSize: hScrollSize, clip: hClip, setClip: hSetClip, frameShows: hFrameShows, site: hSite, openTab: hOpenTab, all: hAll, got: hGot, gotHead: hGotHead, gotBytes: hGotBytes, gotEnd: hGotEnd, hold: hHold, letGo: hLetGo, due: hDue, showImage: hShowImage, referrer: hReferrer, headers: hHeaders, policed: hPoliced, forbidStyle: hForbidStyle, underPolicy: hUnderPolicy, scriptLine: hScriptLine, sheetWaits: hSheetWaits, nodesIn: hNodesIn, withHandlers: hWithHandlers, tabShows: hTabShows, closeTab: hCloseTab, socketOpen: hSocketOpen, socketSend: hSocketSend, socketClose: hSocketClose, importRule: hImportRule, importHash: hImportHash, loadsFonts: hLoadsFonts, addFont: hAddFont, dropFont: hDropFont, localFont: hLocalFont, animated: hAnimated, cNew: hCNew, cDrop: hCDrop, cReset: hCReset, cEmpty: hCEmpty, cShow: hCShow, cSave: hCSave, cRestore: hCRestore, cMatrix: hCMatrix, cPaint: hCPaint, cSet: hCSet, cDash: hCDash, cShadow: hCShadow, cFilter: hCFilter, cPath: hCPath, cFill: hCFill, cStroke: hCStroke, cClip: hCClip, cRect: hCRect, cHit: hCHit, cDraw: hCDraw, cRead: hCRead, cWrite: hCWrite, cSnap: hCSnap, cPicture: hCPicture, cNode: hCNode, cDecode: hCDecode, cColor: hCColor, cPng: hCPng, cText: hCText, gl: hGl, glNames: hGlNames, glNew: hGlNew, glWork: hGlWork, glExtensions: hGlExtensions, glPicture: hGlPicture, sound: hSound, media: hMedia, trace: hTrace, animatedAttr: hAnimatedAttr, expectedHash: hExpectedHash, like: hLike, looseNodes: hLooseNodes, dropNodes: hDropNodes, nowLoose: hNowLoose, marks: hMarks, field: hField, focus: hFocus, loadScript: hLoadScript, database: hDatabase, setDatabase: hSetDatabase, disk: hDisk, dropDatabase: hDropDatabase, hostOf: hHostOf, cleanRules: hCleanRules, cleanParse: hCleanParse, cleanPage: hCleanPage, cleanOpen: hCleanOpen, cleanMore: hCleanMore, cleanDrop: hCleanDrop, services: hServices, paintable: hPaintable, clearSite: hClearSite, pseudoStyle: hPseudoStyle, important: hImportant, registerProperty: hRegisterProperty, registration: hRegistration, containerMatches: hContainerMatches, inPx: hInPx, pseudoRects: hPseudoRects, viewTransition: hViewTransition, imageDensity: hImageDensity,
} = gazda;

const HTML = 'http://www.w3.org/1999/xhtml', SVG = 'http://www.w3.org/2000/svg', MATHML = 'http://www.w3.org/1998/Math/MathML';
const XML = 'http://www.w3.org/XML/1998/namespace', XMLNS = 'http://www.w3.org/2000/xmlns/';
/** Does the screen feel fingers (`Pagina::has_touch`)? */
const hasTouch = hFull('touch') === true;
const ELEMENT = 1, ATTRIBUTE = 2, TEXT = 3, CDATA = 4, PI = 7, COMMENT = 8, DOCUMENT = 9, DOCTYPE = 10, FRAGMENT = 11;

const { create: oCreate, defineProperty: oDefine, getOwnPropertyDescriptor: oGetDesc, getOwnPropertyNames: oNames, setPrototypeOf: oSetProto } = Object;
/** `oPut(o, k, v, writable, enumerable, configurable)` = `oDefine(o, k, { value: v, … })` without the descriptor object; an `undefined` flag is left out (part 370). */
const oPut = newRealm.put;
const { apply: rApply, ownKeys: rOwnKeys, get: rGet, set: rSet, has: rHas, construct: rConstruct } = Reflect;

// ---- platform objects: the engine keeps their state, so scripts cannot see or fake it

/** `brand(object, state)` gives the object its hidden state, `S(object)` reads it (a TypeError = not one of ours). */
const { brand, state: S, branded, waiting, charge } = newRealm;
/** Does what a script does now come from the user ("transient activation", HTML 6.4)? */
const userActive = () => X.byUser || hNow() - X.pressedAt < 5000;
/** One press lets scripts do one such thing ("consume user activation"). */
const usedUp = () => { X.pressedAt = -Infinity; X.byUser = false; };
/** The window of the page's script at work. */
const caller = () => { const w = newRealm.caller(); return w !== undefined && branded(w) ? w : X.running; };
/** The window of the script with which the work of now began: addresses are read from it. */
const entryWindow = () => { const w = newRealm.caller(true); return w !== undefined && branded(w) && !S(w).dead ? w : S(X.running).dead ? win : X.running; };
const illegal = () => { throw new TypeError('Illegal constructor'); };

// ---- Web IDL conversions

const str = (v) => `${v}`;
const strOrNull = (v) => (v === null || v === undefined ? null : `${v}`);
const nsArg = (v) => { const s = strOrNull(v); return s === '' ? null : s; };
/** [LegacyNullToEmptyString] */
const strNullEmpty = (v) => (v === null ? '' : `${v}`);
const few = (n, got) => { throw new TypeError(`${n} argument${n > 1 ? 's' : ''} required, but only ${got} present.`); };
const dict = (v) => {
  if (v === undefined || v === null) return {};
  if (typeof v !== 'object' && typeof v !== 'function') throw new TypeError('The options are not an object');
  return v;
};
const callbackOrNull = (v) => (typeof v === 'function' || (typeof v === 'object' && v !== null) ? v : null);

/** Makes a class look like a Web IDL interface and puts it on the global object. */
function idl(C, { constants, expose = true, name = C.name, unscopables } = {}) {
  newRealm.enumerable(C);
  oPut(C.prototype, Symbol.toStringTag, name, undefined, undefined, true);
  if (constants) {
    for (const key in constants) {
      const v = constants[key];
      oPut(C, key, v, undefined, true, undefined);
      oPut(C.prototype, key, v, undefined, true, undefined);
    }
  }
  if (unscopables) {
    const u = oCreate(null);
    for (const k of unscopables) u[k] = true;
    oDefine(C.prototype, Symbol.unscopables, { value: u, configurable: true });
  }
  if (expose) oPut(win, name, C, true, undefined, true);
  return C;
}

/** A part that most pages never use: `init` defines these globals when a script first asks for one of them. */
function lazy(names, init) {
  let done = false;
  const run = () => { if (!done) { done = true; init(); } };
  // (The engine makes the getter and setter of each name: `get() { run(); return win[k]; }`, `set(v) { run(); win[k] = v; }`; part 320.)
  lazyNames(win, names.split(' '), run, frame?.worker ? WORKER_GLOBALS : undefined);
}

// ---- DOMException

const EXCEPTION_CODES = {
  IndexSizeError: 1, HierarchyRequestError: 3, WrongDocumentError: 4, InvalidCharacterError: 5, NoModificationAllowedError: 7, NotFoundError: 8,
  NotSupportedError: 9, InUseAttributeError: 10, InvalidStateError: 11, SyntaxError: 12, InvalidModificationError: 13, NamespaceError: 14,
  InvalidAccessError: 15, TypeMismatchError: 17, SecurityError: 18, NetworkError: 19, AbortError: 20, URLMismatchError: 21, QuotaExceededError: 22,
  TimeoutError: 23, InvalidNodeTypeError: 24, DataCloneError: 25,
};
class DOMException {
  constructor(message = '', name = 'Error') {
    const m = str(message), n = str(name);
    const e = rConstruct(Error, [], new.target);
    return brand(e, { exception: true, message: m, name: n });
  }
  get name() { return S(this).name; }
  get message() { return S(this).message; }
  get code() { return EXCEPTION_CODES[S(this).name] ?? 0; }
}
oSetProto(DOMException.prototype, Error.prototype);
idl(DOMException, {
  constants: {
    INDEX_SIZE_ERR: 1, DOMSTRING_SIZE_ERR: 2, HIERARCHY_REQUEST_ERR: 3, WRONG_DOCUMENT_ERR: 4, INVALID_CHARACTER_ERR: 5, NO_DATA_ALLOWED_ERR: 6,
    NO_MODIFICATION_ALLOWED_ERR: 7, NOT_FOUND_ERR: 8, NOT_SUPPORTED_ERR: 9, INUSE_ATTRIBUTE_ERR: 10, INVALID_STATE_ERR: 11, SYNTAX_ERR: 12,
    INVALID_MODIFICATION_ERR: 13, NAMESPACE_ERR: 14, INVALID_ACCESS_ERR: 15, VALIDATION_ERR: 16, TYPE_MISMATCH_ERR: 17, SECURITY_ERR: 18,
    NETWORK_ERR: 19, ABORT_ERR: 20, URL_MISMATCH_ERR: 21, QUOTA_EXCEEDED_ERR: 22, TIMEOUT_ERR: 23, INVALID_NODE_TYPE_ERR: 24, DATA_CLONE_ERR: 25,
  },
});
const fail = (name, message) => { throw new DOMException(toldText(message ?? name), name); };
/** Which of our functions the page has called: "Failed to execute 'append' on 'FormData': " (the texts of errors begin so in the other browsers, and some libraries read them). */
function askedOf() {
  const e = newRealm.entered();
  if (e === undefined) return '';
  const [f, self, made] = e, name = oGetDesc(f, 'name')?.value;
  if (typeof name !== 'string' || name === '') return '';
  if (made) return PLAIN_MADE.test(name) ? '' : `Failed to construct '${name}': `;
  const read = name.startsWith('get '), written = name.startsWith('set '), key = read || written ? name.slice(4) : name;
  let on;
  if ((self === undefined || self === win) && oGetDesc(win, key) !== undefined) on = 'Window';
  else if (typeof self === 'function') on = oGetDesc(self, 'name')?.value;
  else if (branded(self)) {
    for (let p = self; p !== null && on === undefined; p = Object.getPrototypeOf(p)) {
      const d = oGetDesc(p, key);
      if (d !== undefined && (d.value === f || d.get === f || d.set === f)) on = oGetDesc(p, Symbol.toStringTag)?.value;
    }
    // (The members that several classes have in common.)
    if (on === undefined) on = oGetDesc(Object.getPrototypeOf(self) ?? {}, Symbol.toStringTag)?.value;
  }
  if (typeof on !== 'string' || on === '' || PLAIN_MADE.test(on)) return '';
  return read ? `Failed to read the '${key}' property from '${on}': ` : written ? `Failed to set the '${key}' property on '${on}': ` : `Failed to execute '${key}' on '${on}': `;
}
const WHOLE_TEXT = /^(?:Failed to (?:fetch|execute|construct|set|resolve)|Illegal invocation|Class constructor|signal|The operation)/, PLAIN_MADE = /Format$|^(?:Collator|Locale|PluralRules|Segmenter|DisplayNames)$/;
/** Some of our texts and how the other browsers say the same. */
const USUAL_TEXTS = {
  __proto__: null, 'not a function': "parameter 1 is not of type 'Function'.", 'The argument is not a Node': "parameter 1 is not of type 'Node'.", 'not an Event': "parameter 1 is not of type 'Event'.", 'The listener is not an object': "parameter 2 is not of type 'Object'.",
  'Not a child of this node': 'The node to be removed is not a child of this node.', 'The new child contains the parent': 'The new child element contains the parent.', 'A document has only one element, after the doctype': 'Only one element on document allowed.', 'A document has only one element': 'Only one element on document allowed.',
  'Empty token': 'The token provided must not be empty.', 'The element has no parent': 'The element has no parent.', 'A document cannot be adopted': "The node provided is of type '#document', which may not be adopted.", 'This node cannot be imported': 'The node provided is a document, which may not be imported.',
  'This element cannot have a shadow root': 'This element does not support attachShadow', 'The element already has a shadow root': 'Shadow root cannot be created on a host which already hosts a shadow tree.', 'Nothing to observe': "The options object must set at least one of 'attributes', 'characterData', or 'childList' to true.",
  'threshold is between 0 and 1': 'Threshold values must be numbers between 0 and 1', 'A margin has to be in px or %': 'rootMargin must be specified in absolute length units or percent.', 'Not base64': 'The string to be decoded is not correctly encoded.', 'Only Latin-1 text': 'The string to be encoded contains characters outside of the Latin1 range.',
  'The request is not open': "The object's state must be OPENED.", 'The answer is not text': "The value is only accessible if the object's 'responseType' is '' or 'text' (was 'json').", 'Bad header name': 'Invalid name', 'The value has characters over U+00FF': 'String contains non ISO-8859-1 code point.', 'A GET request cannot have a body': 'Request with GET/HEAD method cannot have body.',
  'This status has no body': 'Response with null body status cannot have body', 'The parts are not a sequence': 'The provided value cannot be converted to a sequence.', 'not a form': "parameter 1 is not of type 'HTMLFormElement'.", 'not a picture': "The provided value is not of type '(CSSImageValue or HTMLCanvasElement or HTMLImageElement or HTMLVideoElement or ImageBitmap or OffscreenCanvas or SVGImageElement or VideoFrame)'.",
  'The file name cannot be set': 'This input element accepts a filename, which may only be programmatically set to the empty string.', 'This field has no steps': 'This form element is not steppable.', 'The dialog is not in the page': 'The element is not in a Document.', 'The dialog is already open': 'The dialog is already open as a non-modal dialog, and therefore cannot be opened as a modal dialog.',
  'The element is not a popover': 'Not supported on elements that are not popovers.', 'The user did not ask for it': 'HTMLInputElement::showPicker() requires user activation.', 'duration has a value that it cannot have': 'duration must be non-negative or auto', 'The version cannot be 0': 'The version provided must not be 0.', 'The channel is closed': 'Channel is closed',
  'The body was already read': 'body stream already read', 'The user did not allow it': 'Read permission denied.', 'The reader is busy': 'The object is already busy reading Blobs.', 'The stream is locked': 'ReadableStreamDefaultReader constructor can only accept readable streams that are not yet locked to a reader',
};
function toldText(message) {
  if (message === undefined) return '';
  const t = `${message}`;
  if (WHOLE_TEXT.test(t)) return t;
  const said = USUAL_TEXTS[t] ?? t.replace(/^not an? ([A-Z]\w+)$/, "parameter 1 is not of type '$1'.");
  const by = askedOf();
  return by + (t === 'The reference node is not a child of this node' ? (by.includes("'replaceChild'") ? 'The node to be replaced is not a child of this node.' : 'The node before which the new node is to be inserted is not a child of this node.') : said);
}

// ---- lists that scripts read with list[i]: one proxy handler for all of them

/** `items(state)` = array of values (`at`, `size`: one of them, how many, when that is cheaper); `named(state, name)` = value or undefined; `names(state)` = supported names. */
function listHandler({ items, at = (s, i) => items(s)[i], size = (s) => items(s).length, named, names, setNamed, deleteNamed }) {
  const indexOf = (k) => {
    if (typeof k !== 'string') return -1;
    const c = k.charCodeAt(0);
    if (!(c >= 48 && c <= 57)) return -1;
    const n = k >>> 0;
    return n !== 4294967295 && `${n}` === k ? n : -1;
  };
  const lookup = (t, k) => (named && typeof k === 'string' ? named(S(t), k) : undefined);
  return {
    get(t, k, r) {
      const i = indexOf(k);
      if (i >= 0) { const v = at(S(t), i); return v === undefined ? rGet(oCreate(t.constructor?.prototype ?? null), k, r) : v; }
      if (k in t) return rGet(t, k, r);
      return lookup(t, k);
    },
    has(t, k) {
      const i = indexOf(k);
      if (i >= 0) return i < size(S(t));
      return k in t || lookup(t, k) !== undefined;
    },
    getOwnPropertyDescriptor(t, k) {
      const i = indexOf(k);
      if (i >= 0) {
        const v = at(S(t), i);
        return v === undefined ? undefined : { value: v, writable: false, enumerable: true, configurable: true };
      }
      const own = oGetDesc(t, k);
      if (own || k in t) return own;
      const v = lookup(t, k);
      return v === undefined ? undefined : { value: v, writable: !!setNamed, enumerable: !!setNamed, configurable: true };
    },
    ownKeys(t) {
      const keys = [];
      const n = size(S(t));
      for (let i = 0; i < n; i++) keys.push(`${i}`);
      if (names) for (const k of names(S(t))) if (!keys.includes(k) && !(k in t)) keys.push(k);
      for (const k of rOwnKeys(t)) if (!keys.includes(k)) keys.push(k);
      return keys;
    },
    set(t, k, v, r) {
      if (indexOf(k) >= 0) return false;
      if (setNamed && typeof k === 'string' && !(k in t)) { setNamed(S(t), k, v); return true; }
      if (!setNamed && !(k in t) && lookup(t, k) !== undefined) return false;
      const d = oGetDesc(t, k);
      if (d || !(k in t)) return rSet(t, k, v);
      return rSet(t, k, v, r);
    },
    defineProperty(t, k, d) {
      if (indexOf(k) >= 0) return false;
      if (setNamed && typeof k === 'string' && !(k in t)) { setNamed(S(t), k, d.value); return true; }
      if (named && lookup(t, k) !== undefined && !(k in t)) return false;
      return Reflect.defineProperty(t, k, d);
    },
    deleteProperty(t, k) {
      const i = indexOf(k);
      if (i >= 0) return !(i < size(S(t)));
      if (!(k in t) && lookup(t, k) !== undefined) { if (!deleteNamed) return false; deleteNamed(S(t), k); return true; }
      return Reflect.deleteProperty(t, k);
    },
    preventExtensions() { return false; },
  };
}
function makeList(proto, handler, state) {
  const t = brand(oCreate(proto), state);
  return brand(new Proxy(t, handler), state);
}

// ---- errors that nobody caught

const errorText = (e) => { try { return Error.isError(e) || branded(e) ? `${e.name}: ${e.message}` : str(e); } catch { return 'exception'; } };
/** `w` = the window whose script failed; `at` = "line column address" (`newRealm.where`). */
function reportException(e, w = win, at = newRealm.where(e)) {
  if (w !== win) { S(w).api.report(e, at); return; }
  let message = `Uncaught ${errorText(e)}`, [, line, column, file] = /^(\d+) (\d+) (.*)$/s.exec(at ?? '') ?? [null, 0, 0, S(document).url];
  line = +line; column = +column;
  // A page learns nothing about the errors in scripts of other sites that did not allow it to look.
  if (X.muted.has(file)) { message = 'Script error.'; line = column = 0; file = ''; e = null; }
  let handled = false;
  if (!X.reporting) {
    X.reporting = true;
    try {
      const ev = makeEvent(ErrorEvent, 'error', { cancelable: true, message, filename: file, lineno: line, colno: column, error: e });
      handled = !dispatch(S(w), w, ev);
    } finally { X.reporting = false; }
  }
  if (handled) return;
  if (frame?.worker) frame.report(message, file, line, column); else hLog(message);
}
