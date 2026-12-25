// CSS declarations as scripts read and write them (CSSOM 6.7): which properties there are, which values they take and
// how a value is written back; shorthands taken apart and put together. What they mean for the page belongs to the page
// engine. A value that we are not sure about is kept as it is: only what is certainly wrong is refused.

const WIDE = new Set(['inherit', 'initial', 'unset', 'revert', 'revert-layer', 'revert-rule']);
const BOX_SIDES = ['top', 'right', 'bottom', 'left'], FLOWS = ['block-start', 'block-end', 'inline-start', 'inline-end'];
const LINE_STYLES = 'none hidden dotted dashed solid double groove ridge inset outset';

/**
 * What a longhand takes: words and types. `=color` is the word itself; `len` a length, `pct` a percentage, `num`, `int`, `time`, `angle`, `color`,
 * `url`, `image`, `string`, `ident` (any name), `fn` (any function), `any` (whatever is well formed); `+` = not negative,
 * `{1,2}` = how many, `#` = a list with commas.
 */
/** (One for all the windows: it is always the same.) */
const CSS_ = (X.css ??= { grammar: new Map(), shorthands: new Map(), inShort: new Map(), initial: new Map(), seen: new Map(), known: null, computed: null, aliases: null });
const GRAMMAR = CSS_.grammar, NEW_CSS = GRAMMAR.size === 0;
function defineGrammar() {
  const says = (names, grammar) => { for (const n of names.split(' ')) GRAMMAR.set(n, grammar); };
  const size = 'len+ pct+ min-content max-content fit-content stretch -webkit-fill-available -moz-available -webkit-fit-content -moz-fit-content -webkit-min-content -webkit-max-content intrinsic';
  says('width height inline-size block-size', `auto ${size}`);
  says('min-width min-height min-inline-size min-block-size', `auto ${size}`);
  says('max-width max-height max-inline-size max-block-size', `none ${size}`);
  says(`top right bottom left ${FLOWS.map((f) => `inset-${f}`).join(' ')} ${[...BOX_SIDES, ...FLOWS].map((f) => `margin-${f}`).join(' ')}`, 'auto len pct');
  says([...BOX_SIDES, ...FLOWS].map((f) => `padding-${f}`).join(' '), 'len+ pct+');
  says([...BOX_SIDES, ...FLOWS].map((f) => `scroll-margin-${f}`).join(' '), 'len');
  says([...BOX_SIDES, ...FLOWS].map((f) => `scroll-padding-${f}`).join(' '), 'auto len+ pct+');
  says(`${[...BOX_SIDES, ...FLOWS].map((f) => `border-${f}-width`).join(' ')} outline-width column-rule-width row-rule-width`, 'thin medium thick hairline len+');
  says('-webkit-text-stroke-width', 'thin medium thick len+');
  says(`${[...BOX_SIDES, ...FLOWS].map((f) => `border-${f}-style`).join(' ')} column-rule-style row-rule-style`, LINE_STYLES);
  says('outline-style', 'auto none dotted dashed solid double groove ridge inset outset');
  says(`color background-color ${[...BOX_SIDES, ...FLOWS].map((f) => `border-${f}-color`).join(' ')} text-decoration-color text-emphasis-color column-rule-color row-rule-color flood-color lighting-color stop-color -webkit-text-fill-color -webkit-text-stroke-color -webkit-tap-highlight-color`, 'color');
  says('outline-color caret-color accent-color', 'auto color');
  says('border-top-left-radius border-top-right-radius border-bottom-right-radius border-bottom-left-radius border-start-start-radius border-start-end-radius border-end-start-radius border-end-end-radius', 'len+ pct+ {1,2}');
  says('corner-top-left-shape corner-top-right-shape corner-bottom-right-shape corner-bottom-left-shape corner-start-start-shape corner-start-end-shape corner-end-start-shape corner-end-end-shape', 'any');
  says('opacity fill-opacity stroke-opacity stop-opacity flood-opacity shape-image-threshold', 'num pct');
  says('z-index', 'auto int');
  says('order', 'int');
  says('aspect-ratio', 'any');
  says('orphans widows', 'int+');
  says('tab-size', 'num+ len+');
  says('flex-grow flex-shrink', 'num+');
  says('flex-basis', `auto content ${size}`);
  says('flex-direction', 'row row-reverse column column-reverse');
  says('flex-wrap', 'nowrap wrap wrap-reverse balance {1,2}');
  says('display', 'block inline run-in flow flow-root table flex grid ruby list-item contents none table-row-group table-header-group table-footer-group table-row table-cell table-column-group table-column table-caption ruby-base ruby-text ruby-base-container ruby-text-container inline-block inline-table inline-flex inline-grid math grid-lanes inline-grid-lanes -webkit-box -webkit-inline-box -webkit-flex -webkit-inline-flex {1,3}');
  says('position', 'static relative absolute sticky fixed -webkit-sticky fn');
  says('float', 'none left right inline-start inline-end fn');
  says('clear', 'none left right both inline-start inline-end');
  says('visibility', 'visible hidden collapse');
  says('content-visibility', 'visible auto hidden');
  says('box-sizing', 'content-box border-box');
  says('overflow-x overflow-y overflow-block overflow-inline', 'visible hidden clip scroll auto overlay');
  says('overscroll-behavior-x overscroll-behavior-y overscroll-behavior-block overscroll-behavior-inline', 'contain none auto chain');
  says('font-size', 'xx-small x-small small medium large x-large xx-large xxx-large larger smaller math len+ pct+');
  says('font-weight', 'normal bold bolder lighter num+');
  says('font-style', 'normal italic oblique angle {1,2}');
  says('font-stretch', 'normal ultra-condensed extra-condensed condensed semi-condensed semi-expanded expanded extra-expanded ultra-expanded pct+');
  says('font-kerning', 'auto normal none');
  says('font-optical-sizing', 'auto none');
  says('font-size-adjust', 'none ex-height cap-height ch-width ic-width ic-height from-font num+ {1,2}');
  says('font-variant-caps', 'normal small-caps all-small-caps petite-caps all-petite-caps unicase titling-caps');
  says('font-variant-position', 'normal sub super');
  says('font-variant-emoji', 'normal text emoji unicode');
  says('font-variant-ligatures', 'normal none common-ligatures no-common-ligatures discretionary-ligatures no-discretionary-ligatures historical-ligatures no-historical-ligatures contextual no-contextual {1,4}');
  says('font-variant-numeric', 'normal lining-nums oldstyle-nums proportional-nums tabular-nums diagonal-fractions stacked-fractions ordinal slashed-zero {1,5}');
  says('font-variant-east-asian', 'normal jis78 jis83 jis90 jis04 simplified traditional full-width proportional-width ruby {1,3}');
  says('font-variant-alternates', 'normal historical-forms fn {1,7}');
  says('line-height', 'normal num+ len+ pct+');
  says('letter-spacing word-spacing', 'normal len pct');
  says('text-align', 'start end left right center justify match-parent justify-all -webkit-center -webkit-left -webkit-right -webkit-match-parent');
  says('text-align-last', 'auto start end left right center justify match-parent');
  says('text-transform', 'none capitalize uppercase lowercase full-width full-size-kana math-auto {1,3}');
  says('text-indent', 'len pct hanging each-line {1,3}');
  says('text-decoration-line', 'none underline overline line-through blink spelling-error grammar-error {1,4}');
  says('text-decoration-style', 'solid double dotted dashed wavy');
  says('text-decoration-thickness', 'auto from-font len pct');
  says('text-overflow', 'clip ellipsis string fn {1,2}');
  says('white-space-collapse', 'collapse preserve preserve-breaks preserve-spaces break-spaces discard');
  says('text-wrap-mode', 'wrap nowrap');
  says('text-wrap-style', 'auto balance stable pretty avoid-orphans');
  says('word-break', 'normal break-all keep-all break-word auto-phrase manual');
  says('overflow-wrap', 'normal break-word anywhere');
  says('hyphens', 'none manual auto');
  says('line-break', 'auto loose normal strict anywhere');
  says('direction', 'ltr rtl');
  says('unicode-bidi', 'normal embed isolate bidi-override isolate-override plaintext');
  says('writing-mode', 'horizontal-tb vertical-rl vertical-lr sideways-rl sideways-lr lr lr-tb rl rl-tb tb tb-rl');
  says('text-orientation', 'mixed upright sideways sideways-right');
  says('vertical-align', 'baseline sub super text-top text-bottom middle top bottom -webkit-baseline-middle len pct');
  says('list-style-position', 'inside outside');
  says('list-style-image border-image-source mask-border-source', 'none url image');
  says('table-layout', 'auto fixed');
  says('border-collapse', 'collapse separate');
  says('empty-cells', 'show hide');
  says('caption-side', 'top bottom block-start block-end inline-start inline-end');
  says('column-count', 'auto int+');
  says('column-width', 'auto len+');
  says('column-fill', 'auto balance balance-all');
  says('column-span', 'none all auto');
  says('row-gap column-gap', 'normal len+ pct+');
  says('resize', 'none both horizontal vertical block inline');
  says('user-select', 'auto text none contain all');
  says('pointer-events', 'auto none visiblepainted visiblefill visiblestroke visible painted fill stroke all bounding-box');
  says('object-fit', 'fill contain cover none scale-down');
  says('mix-blend-mode', 'normal multiply screen overlay darken lighten color-dodge color-burn hard-light soft-light difference exclusion hue saturation =color luminosity plus-darker plus-lighter');
  says('isolation', 'auto isolate');
  says('scroll-behavior', 'auto smooth instant');
  says('backface-visibility', 'visible hidden');
  says('transform-style', 'flat preserve-3d');
  says('perspective', 'none len+');
  says('break-before break-after', 'auto avoid avoid-page page left right recto verso avoid-column column avoid-region region always all');
  says('break-inside', 'auto avoid avoid-page avoid-column avoid-region');
  says('background-image', 'none url image #');
  says('background-attachment', 'scroll fixed local #');
  says('background-clip', 'border-box padding-box content-box text border-area {1,2} #');
  says('background-origin', 'border-box padding-box content-box #');
  says('background-size', 'cover contain auto len+ pct+ {1,2} #');
  says('background-position-x', 'left center right x-start x-end len pct {1,2} #');
  says('background-position-y', 'top center bottom y-start y-end len pct {1,2} #');
  says('background-repeat', 'repeat-x repeat-y repeat space round no-repeat {1,2} #');
  says('background-blend-mode', 'normal multiply screen overlay darken lighten color-dodge color-burn hard-light soft-light difference exclusion hue saturation =color luminosity #');
  says('text-decoration-inset', 'auto len {1,2}');
  says('transition-duration animation-duration', 'auto time+ #');
  says('transition-delay animation-delay', 'time #');
  says('transition-property', 'none all ident #');
  says('transition-behavior', 'normal allow-discrete #');
  says('transition-timing-function animation-timing-function', 'ease linear ease-in ease-out ease-in-out step-start step-end fn #');
  says('animation-name', 'none ident string #');
  says('animation-iteration-count', 'infinite num+ #');
  says('animation-direction', 'normal reverse alternate alternate-reverse #');
  says('animation-fill-mode', 'none forwards backwards both #');
  says('animation-play-state', 'running paused #');
  says('animation-composition', 'replace add accumulate #');
  says('transform', 'none fn {1,99}');
  says('filter backdrop-filter', 'none url fn {1,99}');
  says('image-rendering', 'auto smooth high-quality pixelated crisp-edges optimizespeed optimizequality -webkit-optimize-contrast');
  says('appearance', 'none auto base base-select searchfield textarea checkbox radio menulist listbox meter progress-bar button textfield menulist-button');
  says('align-content', 'normal first last baseline space-between space-around space-evenly stretch center start end flex-start flex-end safe unsafe {1,2}');
  says('justify-content', 'normal first last baseline space-between space-around space-evenly stretch center start end flex-start flex-end safe unsafe left right {1,2}');
  says('align-items', 'normal stretch first last baseline center start end self-start self-end flex-start flex-end anchor-center safe unsafe {1,2}');
  says('align-self', 'auto normal stretch first last baseline center start end self-start self-end flex-start flex-end anchor-center safe unsafe {1,2}');
  says('justify-items', 'normal stretch first last baseline center start end self-start self-end flex-start flex-end anchor-center safe unsafe left right legacy {1,2}');
  says('justify-self', 'auto normal stretch first last baseline center start end self-start self-end flex-start flex-end anchor-center safe unsafe left right {1,2}');
  says('alignment-baseline', 'auto baseline alphabetic ideographic middle central mathematical hanging text-bottom text-top top center bottom text-before-edge text-after-edge before-edge after-edge');
  says('anchor-name', 'none ident #');
  says('anchor-scope', 'none all ident #');
  says('timeline-scope', 'none all ident #');
  says('animation-range-start animation-range-end', 'normal len pct ident {1,2} #');
  says('animation-timeline', 'auto none ident fn #');
  says('baseline-shift', 'baseline sub super top center bottom len pct');
  says('baseline-source', 'auto first last');
  // (CSS Gaps 1: how far a rule stops before its ends and its crossings.)
  says('column-rule-inset-cap-start column-rule-inset-cap-end column-rule-inset-junction-start column-rule-inset-junction-end row-rule-inset-cap-start row-rule-inset-cap-end row-rule-inset-junction-start row-rule-inset-junction-end', 'len pct overlap-join');
  says('column-rule-break row-rule-break', 'none normal intersection');
  says('column-rule-visibility-items row-rule-visibility-items', 'all around between normal');
  says('rule-overlap', 'row-over-column column-over-row');
  says('border-image-outset mask-border-outset', 'len+ num+ {1,4}');
  // (CSS Borders 4: the parts of `box-shadow` as longhands of their own, each a list; `border-clip`.)
  says('box-shadow-color', 'color #');
  says('box-shadow-offset', 'none len {1,2} #');
  says('box-shadow-blur', 'len+ #');
  says('box-shadow-spread', 'len #');
  says('box-shadow-position', 'outset inset #');
  says('border-clip', 'normal len+ pct+ fr+ {1,99}');
  says('border-image-slice mask-border-slice', 'num+ pct+ fill {1,5}');
  says('border-image-width mask-border-width', 'auto len+ pct+ num+ {1,4}');
  says('border-image-repeat mask-border-repeat', 'stretch repeat round space {1,2}');
  says('mask-border-mode', 'luminance alpha');
  says('border-spacing', 'len+ {1,2}');
  says('box-decoration-break -webkit-box-decoration-break', 'slice clone');
  says('buffered-rendering', 'auto dynamic static');
  says('clip', 'auto fn');
  says('clip-path', 'none url fn border-box padding-box content-box margin-box fill-box stroke-box view-box {1,2}');
  says('border-shape', 'none fn border-box padding-box content-box margin-box half-border-box fill-box stroke-box view-box {1,4}');
  says('clip-rule fill-rule', 'nonzero evenodd');
  says('color-interpolation color-interpolation-filters', 'auto srgb linearrgb');
  says('color-rendering', 'auto optimizespeed optimizequality');
  says('contain', 'none strict content size inline-size block-size layout style paint {1,6}');
  says('contain-intrinsic-width contain-intrinsic-height contain-intrinsic-block-size contain-intrinsic-inline-size', 'auto none len+ {1,2}');
  says('container-name', 'none ident {1,99}');
  says('container-type', 'normal size inline-size scroll-state anchored {1,3}');
  says('counter-increment counter-reset counter-set', 'none ident int fn {1,99}');
  says('cx cy x y', 'len pct');
  says('r', 'len+ pct+');
  says('rx ry', 'auto len+ pct+');
  says('d', 'none fn');
  says('dominant-baseline', 'auto text-bottom alphabetic ideographic middle central mathematical hanging text-top use-script no-change reset-size text-after-edge text-before-edge');
  says('field-sizing', 'fixed content');
  says('fill stroke', 'none context-fill context-stroke color url {1,2}');
  says('path-length', 'none len+');
  says('font-language-override', 'normal string');
  says('font-palette', 'normal light dark ident fn');
  says('font-synthesis-weight font-synthesis-small-caps font-synthesis-position', 'auto none');
  says('font-synthesis-style', 'auto none oblique-only');
  says('forced-color-adjust', 'auto none preserve-parent-color');
  says('grid-auto-columns grid-auto-rows', 'auto min-content max-content len+ pct+ fr+ fn {1,99}');
  says('grid-auto-flow', 'normal row column dense {1,2}');
  says('grid-row-start grid-row-end grid-column-start grid-column-end', 'auto span int ident {1,3}');
  says('grid-template-areas', 'none string {1,999}');
  says('hanging-punctuation', 'none first force-end allow-end last {1,3}');
  says('hyphenate-character', 'auto string');
  says('hyphenate-limit-chars', 'auto int {1,3}');
  says('image-orientation', 'none from-image angle flip {1,2}');
  says('interactivity', 'auto inert');
  says('interpolate-size', 'numeric-only allow-keywords');
  says('line-clamp -webkit-line-clamp', 'none int+');
  says('list-style-type', 'none ident string fn');
  says('marker-start marker-mid marker-end', 'none url');
  says('mask-clip', 'border-box padding-box content-box margin-box fill-box stroke-box view-box no-clip border padding content text #');
  says('mask-origin', 'border-box padding-box content-box margin-box fill-box stroke-box view-box #');
  says('mask-composite', 'add subtract intersect exclude source-over source-in source-out source-atop xor clear copy destination-over destination-in destination-out destination-atop #');
  says('mask-image', 'none url image #');
  says('mask-mode', 'alpha luminance match-source #');
  says('mask-repeat', 'repeat-x repeat-y repeat space round no-repeat {1,2} #');
  says('mask-size', 'cover contain auto len+ pct+ {1,2} #');
  says('mask-type', 'luminance alpha');
  says('math-depth', 'auto-add fn int');
  says('math-shift math-style', 'normal compact');
  says('object-view-box', 'none fn');
  says('offset-distance', 'len pct');
  says('offset-path', 'none url fn border-box padding-box content-box margin-box fill-box stroke-box view-box {1,2}');
  says('offset-rotate', 'auto reverse angle {1,2}');
  says('outline-offset', 'len');
  says('overflow-anchor', 'auto none');
  says('overflow-clip-margin', 'border-box padding-box content-box len+ {1,2}');
  says('overlay', 'none auto');
  says('page', 'auto ident');
  says('paint-order', 'normal fill stroke markers {1,3}');
  says('position-visibility', 'always anchors-valid anchors-visible anchor-visible no-overflow {1,3}');
  says('print-color-adjust', 'economy exact');
  says('quotes', 'auto none match-parent string {1,99}');
  says('reading-order', 'int');
  says('rotate', 'none angle x y z num {1,4}');
  says('scale', 'none num pct {1,3}');
  says('translate', 'none len pct {1,3}');
  says('ruby-align', 'start center space-between space-around');
  says('ruby-position', 'alternate over under inter-character {1,2}');
  says('scroll-snap-align', 'none start end center {1,2}');
  says('scroll-snap-stop', 'normal always');
  says('scroll-snap-type', 'none x y block inline both mandatory proximity {1,2}');
  says('scrollbar-gutter', 'auto stable both-edges {1,2}');
  says('scrollbar-width', 'auto thin none');
  says('shape-margin', 'len+ pct+');
  says('shape-outside', 'none url image fn border-box padding-box content-box margin-box fill-box stroke-box view-box {1,2}');
  says('shape-rendering', 'auto optimizespeed crispedges geometricprecision');
  says('speak', 'auto never always normal none');
  says('stroke-dashoffset', 'len pct num');
  says('stroke-linecap', 'butt round square');
  says('stroke-linejoin', 'miter miter-clip round bevel arcs');
  says('stroke-miterlimit', 'num+');
  says('stroke-width', 'len+ pct+ num+');
  says('text-anchor', 'start middle end');
  says('text-autospace', 'normal auto no-autospace ideograph-alpha ideograph-numeric punctuation insert replace {1,4}');
  says('text-box-trim', 'none trim-start trim-end trim-both');
  says('text-combine-upright', 'none all digits int+ {1,2}');
  says('text-decoration-skip-ink', 'auto none all');
  says('text-emphasis-position', 'auto over under right left {1,2}');
  says('text-emphasis-style', 'none filled open dot circle double-circle triangle sesame string {1,2}');
  says('text-justify', 'auto none inter-word inter-character distribute inter-ideograph');
  says('text-rendering', 'auto optimizespeed optimizelegibility geometricprecision');
  says('text-size-adjust', 'none auto pct+');
  says('text-spacing-trim', 'normal auto space-all space-first trim-start trim-both trim-all');
  says('text-underline-offset', 'auto len pct');
  says('text-underline-position', 'auto from-font under left right {1,2}');
  says('touch-action', 'auto none pan-x pan-y pan-left pan-right pan-up pan-down pinch-zoom double-tap-zoom manipulation {1,4}');
  says('transform-box', 'content-box border-box fill-box stroke-box view-box');
  says('vector-effect', 'none non-scaling-stroke non-scaling-size non-rotation fixed-position {1,4}');
  says('zoom', 'normal reset document auto num+ pct+');
  says('column-height', 'auto len+');
  says('stroke-dasharray', 'none len+ pct+ num+ {1,99} #');
  says('will-change', 'auto ident #');
  says('column-wrap', 'auto nowrap wrap');
  // Those whose values are only looked at as a whole.
  says('align-tracks justify-tracks box-shadow color-scheme content cursor dynamic-range-limit font-family font-feature-settings font-variation-settings grid-template-columns grid-template-rows initial-letter ' +
    'mask-position object-position offset-anchor offset-position perspective-origin position-anchor position-area position-try-fallbacks position-try-order reading-flow ' +
    'scroll-initial-target scroll-marker-group scroll-target-group scroll-timeline-axis scroll-timeline-name scrollbar-color text-box-edge text-shadow transform-origin view-timeline-axis ' +
    'view-timeline-inset view-timeline-name view-transition-class view-transition-name view-transition-group view-transition-scope -webkit-box-align -webkit-box-direction -webkit-box-flex -webkit-box-ordinal-group ' +
    '-webkit-box-orient -webkit-box-pack -webkit-box-reflect -webkit-font-smoothing -webkit-locale -webkit-mask-box-image -webkit-mask-box-image-outset -webkit-mask-box-image-repeat -webkit-mask-box-image-slice -webkit-mask-box-image-source -webkit-mask-box-image-width -webkit-rtl-ordering -webkit-text-combine ' +
    '-webkit-text-orientation -webkit-text-security -webkit-user-drag -webkit-user-modify -webkit-app-region app-region', 'any');
}
if (NEW_CSS) defineGrammar();
/** Descriptors of `@font-face`, `@page`, `@counter-style`, `@property`: known only there. */
const DESCRIPTORS = new Set('src unicode-range font-display ascent-override descent-override line-gap-override size-adjust font-named-instance size page-orientation marks bleed margin system negative prefix suffix range pad fallback symbols additive-symbols speak-as syntax inherits initial-value base-palette override-colors navigation types result'.split(' '));

const ALIASES = (CSS_.aliases ??= new Map(('word-wrap:overflow-wrap grid-gap:gap grid-row-gap:row-gap grid-column-gap:column-gap font-width:font-stretch -webkit-text-size-adjust:text-size-adjust page-break-before:break-before page-break-after:break-after page-break-inside:break-inside ' +
  '-epub-word-break:word-break -webkit-border-radius:border-radius ' +
  // (From before `margin-inline-start` and its like.)
  ['margin', 'padding', 'border'].flatMap((b) => [['start', 'inline-start'], ['end', 'inline-end'], ['before', 'block-start'], ['after', 'block-end']].flatMap(([o, n]) => (b === 'border' ? ['', '-color', '-style', '-width'] : ['']).map((x) => `-webkit-${b}-${o}${x}:${b}-${n}${x}`))).join(' ') +
  ' -webkit-logical-width:inline-size -webkit-logical-height:block-size -webkit-min-logical-width:min-inline-size -webkit-min-logical-height:min-block-size -webkit-max-logical-width:max-inline-size -webkit-max-logical-height:max-block-size ' +
  '-webkit-print-color-adjust:print-color-adjust -webkit-hyphens:hyphens ' +
  ('align-content align-items align-self animation animation-delay animation-direction animation-duration animation-fill-mode animation-iteration-count animation-name animation-play-state animation-timing-function appearance backface-visibility ' +
  'background-clip background-origin background-size border-bottom-left-radius border-bottom-right-radius border-top-left-radius border-top-right-radius box-shadow box-sizing clip-path column-count column-gap column-rule ' +
  'column-rule-color column-rule-style column-rule-width column-span column-width columns filter backdrop-filter flex flex-basis flex-direction flex-flow flex-grow flex-shrink flex-wrap justify-content mask mask-clip mask-composite mask-image mask-origin mask-position ' +
  'mask-repeat mask-size opacity order perspective perspective-origin shape-image-threshold shape-margin shape-outside text-emphasis text-emphasis-color text-emphasis-position text-emphasis-style transform transform-origin transform-style ' +
  'transition transition-delay transition-duration transition-property transition-timing-function user-select line-break writing-mode').split(' ').map((n) => `-webkit-${n}:${n}`).join(' ')).split(' ').map((x) => x.split(':'))));

// ---- values

const CSS_NUMBER = /^[+-]?(?:\d+(?:\.\d+)?|\.\d+)(?:e[+-]?\d+)?/i;
const LENGTHS = new Set('px cm mm q in pc pt em ex ch cap ic lh rem rex rch rcap ric rlh vw vh vi vb vmin vmax svw svh svi svb svmin svmax lvw lvh lvi lvb lvmin lvmax dvw dvh dvi dvb dvmin dvmax cqw cqh cqi cqb cqmin cqmax'.split(' '));
const MATH = /^-?(?:calc|min|max|clamp|round|mod|rem|abs|sign|sin|cos|tan|asin|acos|atan|atan2|pow|sqrt|hypot|log|exp|env|anchor|anchor-size|fit-content|calc-size|progress|sibling-index|sibling-count|if|attr|random|-webkit-calc|-moz-calc)\(/i;
const COLOR_FN = /^(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch|color|color-mix|light-dark|contrast-color|device-cmyk|alpha)\(/i;
const IMAGE_FN = /^(?:-webkit-|-moz-|-o-)?(?:repeating-)?(?:linear|radial|conic)-gradient\(|^(?:-webkit-)?(?:image-set|cross-fade|canvas|gradient|image|paint|element)\(/i;
const SYSTEM_COLORS = new Set('accentcolor accentcolortext activetext activeborder activecaption appworkspace background buttonborder buttonface buttonhighlight buttonshadow buttontext canvas canvastext captiontext field fieldtext graytext highlight highlighttext inactiveborder inactivecaption inactivecaptiontext infobackground infotext linktext mark marktext menu menutext scrollbar selecteditem selecteditemtext threeddarkshadow threedface threedhighlight threedlightshadow threedshadow visitedtext window windowframe windowtext -webkit-link -webkit-text -webkit-focus-ring-color -webkit-activelink'.split(' '));

// ---- numbers with units, and what `calc()` says (CSS Values 4, 10; CSS Typed OM, 5): plain trees.
// { num: 'unit', v, u } or { num: 'sum' | 'product' | 'min' | 'max' | 'clamp' | 'negate' | 'invert', l: [trees] };
// the other functions are { num: 'fn', f: 'round', way: 'up', l: [trees] }.

const unitNode = (v, u) => ({ num: 'unit', v, u });
const UNIT_BASES = { number: '', percent: 'percent', deg: 'angle', rad: 'angle', grad: 'angle', turn: 'angle', s: 'time', ms: 'time', hz: 'frequency', khz: 'frequency', dpi: 'resolution', dpcm: 'resolution', dppx: 'resolution', fr: 'flex' };
/** What a unit measures; '' = a plain number, undefined = there is no such unit. */
const unitBase = (u) => (LENGTHS.has(u) ? 'length' : Object.hasOwn(UNIT_BASES, u) ? UNIT_BASES[u] : undefined);
/** Units that are always so many of the first one of their kind. */
const FIXED_UNITS = { px: [1, 'px'], cm: [96 / 2.54, 'px'], mm: [9.6 / 2.54, 'px'], q: [2.4 / 2.54, 'px'], in: [96, 'px'], pt: [4 / 3, 'px'], pc: [16, 'px'], deg: [1, 'deg'], rad: [180 / Math.PI, 'deg'], grad: [0.9, 'deg'], turn: [360, 'deg'], s: [1, 's'], ms: [0.001, 's'], hz: [1, 'hz'], khz: [1000, 'hz'], dppx: [1, 'dppx'], dpi: [1 / 96, 'dppx'], dpcm: [2.54 / 96, 'dppx'] };
const canonNode = (n) => { const f = Object.hasOwn(FIXED_UNITS, n.u) ? FIXED_UNITS[n.u] : undefined; return f === undefined || f[1] === n.u ? n : unitNode(n.v * f[0], f[1]); };
function convertUnit(n, u) {
  if (n.u === u) return n;
  const a = canonNode(n), f = Object.hasOwn(FIXED_UNITS, u) ? FIXED_UNITS[u] : undefined;
  return f === undefined || a.u !== f[1] ? null : unitNode(a.v / f[0], u);
}
/** The type of a tree: { length: 1, hint: 'length' }; null = its units do not go together. */
function numType(n) {
  if (n.num === 'unit') { const b = unitBase(n.u); return b === '' ? {} : { [b]: 1 }; }
  if (n.type !== undefined) return n.type;
  if (n.num === 'fn') return (n.type = functionType(n.f, n.l.map(numType)));
  let t = numType(n.l[0]);
  if (n.num === 'invert' && t !== null) { const r = {}; for (const k in t) r[k] = k === 'hint' ? t[k] : -t[k]; t = r; }
  for (let i = 1; i < n.l.length && t !== null; i++) { const b = numType(n.l[i]); t = b === null ? null : n.num === 'product' ? timesTypes(t, b) : sameTypes(t, b); }
  return (n.type = t);
}
/** The type of what a function gives; null = its arguments do not fit. */
function functionType(f, l) {
  if (l.includes(null)) return null;
  const plain = (t) => Object.keys(t).length === 0, angle = (t) => t.angle === 1 && Object.keys(t).length === 1, one = l.length === 1;
  switch (f) {
    case 'sin': case 'cos': case 'tan': return one && (plain(l[0]) || angle(l[0])) ? {} : null;
    case 'asin': case 'acos': case 'atan': return one && plain(l[0]) ? { angle: 1 } : null;
    case 'sqrt': case 'exp': return one && plain(l[0]) ? {} : null;
    case 'pow': return l.length === 2 && l.every(plain) ? {} : null;
    case 'log': return l.length <= 2 && l.every(plain) ? {} : null;
    case 'sign': return one ? {} : null;
    case 'abs': return one ? l[0] : null;
    case 'progress': { const t = l.length === 3 ? l.reduce((a, b) => (a === null ? null : sameTypes(a, b))) : null; return t === null ? null : {}; }
    case 'round': if (one) return plain(l[0]) ? {} : null; break;
    // (CSS Values 5, "tree counting": an integer, from the place of the element; nothing inside.)
    case 'sibling-index': case 'sibling-count': return l.length === 0 ? {} : null;
    case 'hypot': break;
  }
  if (f !== 'hypot' && l.length !== 2) return null;
  const t = l.reduce((a, b) => (a === null ? null : sameTypes(a, b)));
  return t === null ? null : f === 'atan2' ? { angle: 1 } : t;
}
const hinted = (t, h) => { const r = { ...t, hint: h }; if (h !== 'percent' && r.percent) { r[h] = (r[h] ?? 0) + r.percent; if (r[h] === 0) delete r[h]; delete r.percent; } return r; };
const equalTypes = (a, b) => [...Object.keys(a), ...Object.keys(b)].every((k) => k === 'hint' || (a[k] ?? 0) === (b[k] ?? 0));
function sameTypes(a, b) {
  if (a.hint && b.hint && a.hint !== b.hint) return null;
  const h = a.hint ?? b.hint;
  if (h) { a = hinted(a, h); b = hinted(b, h); }
  if (equalTypes(a, b)) return h ? { ...a, hint: h } : a;
  if (!a.percent && !b.percent) return null;
  for (const k of ['length', 'angle', 'time', 'frequency', 'resolution', 'flex']) if (a[k] || b[k]) { const x = hinted(a, k), y = hinted(b, k); if (equalTypes(x, y)) return x; }
  return null;
}
function timesTypes(a, b) {
  if (a.hint && b.hint && a.hint !== b.hint) return null;
  const h = a.hint ?? b.hint;
  if (h) { a = hinted(a, h); b = hinted(b, h); }
  const r = { ...a };
  for (const k in b) if (k !== 'hint') { r[k] = (r[k] ?? 0) + b[k]; if (r[k] === 0) delete r[k]; }
  return r;
}
/** The words of the grammar for such a number: `len`, `pct`, `num`… */
function numberWords(n) {
  const t = numType(n);
  if (t === null) return [];
  const k = Object.keys(t).filter((x) => x !== 'hint');
  if (k.length === 0) return ['num'];
  if (k.length > 1 || t[k[0]] !== 1) return [];
  const w = { length: 'len', percent: 'pct', time: 'time', angle: 'angle', flex: 'fr', resolution: 'res', frequency: 'freq' }[k[0]];
  return t.hint ? [w, 'pct'] : [w];
}
/** The sum of trees, put together where their units allow it. */
function sumNode(l) {
  const terms = [], groups = new Map();
  const add = (n, sign) => {
    if (n.num === 'sum') { for (const x of n.l) add(x, sign); return; }
    if (n.num === 'negate') { add(n.l[0], -sign); return; }
    if (n.num !== 'unit') { terms.push(sign < 0 ? { num: 'negate', l: [n] } : n); return; }
    const c = canonNode(n), g = groups.get(c.u);
    if (g === undefined) { const t = { num: 'unit', v: sign * n.v, u: n.u, minus: sign < 0 }; groups.set(c.u, t); terms.push(t); return; }
    if (g.u === n.u) g.v += sign * n.v; else { const a = canonNode(g); g.v = a.v + sign * c.v; g.u = a.u; }
    g.minus = g.v < 0;
  };
  for (const n of l) add(n, 1);
  const out = terms.map((n, i) => (n.num !== 'unit' ? n : i > 0 && n.minus ? { num: 'negate', l: [unitNode(-n.v, n.u)] } : unitNode(n.v, n.u)));
  return out.length === 1 ? out[0] : { num: 'sum', l: out };
}
function productNode(l) {
  let k = 1;
  const rest = [];
  const add = (n) => { if (n.num === 'product') n.l.forEach(add); else if (n.num === 'unit' && n.u === 'number') k *= n.v; else if (n.num === 'negate') { k = -k; add(n.l[0]); } else rest.push(n); };
  l.forEach(add);
  // (`110px / 10px` is a number.)
  for (let i = rest.length - 1; i >= 0; i--) {
    const d = rest[i];
    if (d.num !== 'invert' || d.l[0].num !== 'unit') continue;
    const by = canonNode(d.l[0]), j = rest.findIndex((x) => x.num === 'unit' && canonNode(x).u === by.u);
    if (j < 0) continue;
    k *= canonNode(rest[j]).v / by.v;
    rest.splice(i, 1); rest.splice(j > i ? j - 1 : j, 1);
    i = rest.length;
  }
  const times = (n) => (n.num === 'unit' ? unitNode(n.v * k, n.u) : { num: 'negate', l: [unitNode(n.l[0].v * k, n.l[0].u)] });
  if (rest.length === 0) return unitNode(k, 'number');
  // (The numbers go into the one dimension beside them: `2 * 3px * x` is `6px * x`.)
  if (k !== 1 && rest.length > 1 && rest.filter((x) => x.num === 'unit').length === 1 && rest.every((x) => x.num !== 'unit' || (x.v - x.v === 0 && k - k === 0))) { const j = rest.findIndex((x) => x.num === 'unit'); rest[j] = unitNode(rest[j].v * k, rest[j].u); k = 1; }
  if (rest.length === 1) {
    const [n] = rest;
    if (n.num === 'unit' || k === 1) return n.num === 'unit' ? times(n) : n;
    if (n.num === 'sum' && n.l.every((x) => x.num === 'unit' || (x.num === 'negate' && x.l[0].num === 'unit'))) return sumNode(n.l.map(times));
  }
  return { num: 'product', l: k === 1 ? rest : [unitNode(k, 'number'), ...rest] };
}
/** Everything that can be worked out, in the first unit of each kind. */
function foldNode(n) {
  if (n.num === 'unit') return canonNode(n);
  const l = n.l.map(foldNode);
  if ((n.num === 'min' || n.num === 'max') && l.length === 1) return l[0];
  const all = l.every((x) => x.num === 'unit' && x.u === l[0].u), v = all ? l.map((x) => x.v) : null;
  // (Percentages may be of something negative: only what does not mind that is worked out.)
  if (n.num === 'fn' && l.length === 0) return n;
  if (n.num === 'fn') return all && (l[0].u !== 'percent' || n.f === 'hypot' || n.f === 'round' || n.f === 'mod' || n.f === 'rem') ? callNode(n, l[0].u, v) : { num: 'fn', f: n.f, way: n.way, l };
  switch (n.num) {
    case 'sum': return sumNode(l);
    case 'product': return productNode(l);
    case 'negate': return sumNode([{ num: 'negate', l }]);
    case 'invert': return all && l[0].u === 'number' ? unitNode(1 / v[0], 'number') : { num: 'invert', l };
    default: return all ? unitNode(n.num === 'min' ? Math.min(...v) : n.num === 'max' ? Math.max(...v) : Math.max(v[0], Math.min(v[1], v[2])), l[0].u) : { num: n.num, l };
  }
}
function callNode(n, u, [a, b, ...more]) {
  const num = (v, unit = 'number') => unitNode(v, unit), rad = u === 'deg' ? (a * Math.PI) / 180 : a, deg = (v) => num((v * 180) / Math.PI, 'deg');
  switch (n.f) {
    case 'sin': return num(u === 'deg' && a % 180 === 0 ? 0 * a : Math.sin(rad));
    case 'cos': return num(u === 'deg' && a % 180 === 90 ? 0 : u === 'deg' && a % 180 === -90 ? 0 : Math.cos(rad));
    case 'tan': return num(u === 'deg' && a % 180 === 0 ? 0 * a : u === 'deg' && Math.abs(a % 180) === 90 ? ((a % 360) + 360) % 360 === 90 ? Infinity : -Infinity : Math.tan(rad));
    case 'asin': return deg(Math.asin(a)); case 'acos': return deg(Math.acos(a)); case 'atan': return deg(Math.atan(a)); case 'atan2': return deg(Math.atan2(a, b));
    case 'sqrt': return num(Math.sqrt(a)); case 'exp': return num(Math.exp(a)); case 'pow': return num(a ** b);
    case 'log': return num(b === undefined ? Math.log(a) : b === 1 ? NaN : b === 2 ? Math.log2(a) : b === 10 ? Math.log10(a) : Math.log(a) / Math.log(b) + 0);
    case 'sign': return num(Math.sign(a)); case 'abs': return num(Math.abs(a), u);
    case 'hypot': return num(b === undefined ? Math.abs(a) : Math.hypot(a, b, ...more), u);
    case 'mod': return num(b === 0 || Math.abs(a) === Infinity ? NaN : Math.abs(b) === Infinity ? (a >= 0 === b > 0 || a === 0 ? a : NaN) : ((x) => (x === 0 ? (b < 0 ? -0 : 0) : x))(a - b * Math.floor(a / b)), u);
    case 'rem': return num(a % b, u);
    case 'progress': { const e = more[0], v = b === e ? (n.way ? (a === b ? 0 : (a - b) * Infinity) : 0) : (a - b) / (e - b); return num(n.way ? v : Math.min(1, Math.max(0, v))); }
    default: {
      const s = Math.abs(b ?? 1), away = a < 0 || Object.is(a, -0), zero = away ? -0 : 0;
      if (s === 0 || (Math.abs(a) === Infinity && s === Infinity) || a !== a || s !== s) return num(NaN, u);
      if (Math.abs(a) === Infinity) return num(a, u);
      if (s === Infinity) return num(n.way === 'up' ? (a > 0 ? Infinity : zero) : n.way === 'down' ? (a < 0 ? -Infinity : zero) : zero, u);
      const low = Math.floor(a / s) * s, high = Math.ceil(a / s) * s, v = low === high ? a : n.way === 'up' ? high : n.way === 'down' ? low : n.way === 'to-zero' ? (a < 0 ? high : low) : a - low < high - a ? low : high;
      return num(v === 0 ? zero : v, u);
    }
  }
}
/** Functions of `calc()` that we follow, besides the sums. */
const MATH_CALLS = new Set('round mod rem sin cos tan asin acos atan atan2 pow sqrt hypot log exp abs sign progress'.split(' '));
/** One number with its unit, or a calculation; null = wrong, undefined = it has functions that we do not follow. */
function readNumber(t) {
  const plain = CSS_NUMBER.exec(t);
  if (plain !== null) { const u = lower(t.slice(plain[0].length)), unit = u === '' ? 'number' : u === '%' ? 'percent' : u === 'x' ? 'dppx' : u; return unit !== 'number' && unit !== 'percent' && (u === 'number' || u === 'percent') ? null : unitBase(unit) === undefined ? null : unitNode(+plain[0], unit); }
  let i = 0, unknown = false, open = false;
  const space = () => { const was = i; for (;;) { while (/[\t\n\f\r ]/.test(t[i] ?? '')) i++; if (t[i] !== '/' || t[i + 1] !== '*') return i > was; const e = t.indexOf('*/', i + 2); i = e < 0 ? t.length : e + 2; } };
  const wrong = { wrong: true }, stop = () => { throw wrong; };
  const list = () => {
    const l = [], last = open;
    open = false;
    for (;;) {
      if (last && l.length > 0) { const e = /^[\t\n\f\r ]*none[\t\n\f\r ]*\)/i.exec(t.slice(i)); if (e !== null) { i += e[0].length; open = false; return l; } }
      l.push(sum()); space();
      if (t[i] === ',') { i++; continue; }
      if (t[i++] === ')') { open = last; return l; }
      stop();
    }
  };
  const one = () => {
    space();
    if (t[i] === '(') { i++; const l = list(); return l.length === 1 ? l[0] : stop(); }
    const f = /^(-?[a-z][\w-]*)(\()?/i.exec(t.slice(i, i + 40));
    if (f !== null) {
      i += f[0].length;
      const name = lower(f[1]);
      if (f[2] === undefined) return name === 'pi' ? unitNode(Math.PI, 'number') : name === 'e' ? unitNode(Math.E, 'number') : name === 'infinity' ? unitNode(Infinity, 'number') : name === '-infinity' ? unitNode(-Infinity, 'number') : name === 'nan' ? unitNode(NaN, 'number') : stop();
      if (MATH_CALLS.has(name)) {
        let way;
        if (name === 'round') { const w = /^[\t\n\f\r ]*(nearest|up|down|to-zero)[\t\n\f\r ]*,/i.exec(t.slice(i)); if (w !== null) { i += w[0].length; way = lower(w[1]); } }
        if (name === 'progress') { const w = /^[\t\n\f\r ]*no-clamp[\t\n\f\r ]/i.exec(t.slice(i)); if (w !== null) { i += w[0].length; return { num: 'fn', f: name, way: 'no-clamp', l: list() }; } }
        return { num: 'fn', f: name, way: way === 'nearest' ? undefined : way, l: list() };
      }
      if (name === 'sibling-index' || name === 'sibling-count') { space(); if (t[i++] !== ')') stop(); return { num: 'fn', f: name, l: [] }; }
      if (!/^(?:calc|-webkit-calc|-moz-calc|min|max|clamp)$/.test(name)) { unknown = true; stop(); }
      if (name === 'clamp') {
        // (`none` = there is no such end.)
        const c = /^[\t\n\f\r ]*none[\t\n\f\r ]*,/i.exec(t.slice(i));
        if (c !== null) i += c[0].length;
        open = true;
        const l = list(), top = open === false;
        open = false;
        if (l.length + (c !== null) + top !== 3) stop();
        return c === null && !top ? { num: 'clamp', l } : c !== null && top ? l[0] : { num: top ? 'max' : 'min', l };
      }
      const l = list();
      if (name === 'min' || name === 'max') return { num: name, l };
      return l.length === 1 ? l[0] : stop();
    }
    const m = /^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?(?:%|[a-z]+)?/i.exec(t.slice(i, i + 60));
    if (m === null) stop();
    i += m[0].length;
    return readNumber(m[0]) ?? stop();
  };
  const product = () => { const l = [one()]; for (;;) { const was = i; space(); const o = t[i]; if (o !== '*' && o !== '/') { i = was; return l.length === 1 ? l[0] : productNode(l); } i++; const x = one(); l.push(o === '*' ? x : x.num === 'unit' && x.u === 'number' ? unitNode(1 / x.v, 'number') : { num: 'invert', l: [x] }); } };
  const sum = () => { const l = [product()]; for (;;) { const was = i, gap = space(), o = t[i]; if (o !== '+' && o !== '-') { i = was; break; } i++; if (!gap || !space()) stop(); const x = product(); l.push(o === '+' ? x : { num: 'negate', l: [x] }); } if (l.length === 1) return l[0]; if (numType({ num: 'sum', l }) === null) stop(); return sumNode(l); };
  try {
    const n = one();
    space();
    if (i < t.length || numType(n) === null) return null;
    return n.num === 'unit' && /^-?[a-z-]*calc\(/i.test(t) ? { num: 'sum', l: [n] } : n;
  } catch (e) { if (e !== wrong) throw e; return unknown ? undefined : null; }
}
const numberText = (v) => (Object.is(v, -0) ? '0' : cssNumber(`${v}`));
/** The text of a tree. */
function numText(n, inside = false, bare = false) {
  if (n.num === 'unit') return v0(n, inside, bare);
  if (n.num === 'fn') return `${n.f}(${n.way ? `${n.way}${n.f === 'round' ? ', ' : ' '}` : ''}${n.l.map((x) => numText(x, true, true)).join(', ')})`;
  const l = n.l, open = bare ? '' : inside ? '(' : 'calc(', close = bare ? '' : ')';
  switch (n.num) {
    case 'sum': return open + l.map((x, i) => (i === 0 ? numText(x, true) : x.num === 'negate' ? ` - ${numText(x.l[0], true)}` : ` + ${numText(x, true)}`)).join('') + close;
    case 'product': return open + l.map((x, i) => (i === 0 ? numText(x, true) : x.num === 'invert' ? ` / ${numText(x.l[0], true)}` : ` * ${numText(x, true)}`)).join('') + close;
    case 'negate': return `${open}-${numText(l[0], true)}${close}`;
    case 'invert': return `${open}1 / ${numText(l[0], true)}${close}`;
    default: return `${n.num}(${l.map((x) => numText(x, true, true)).join(', ')})`;
  }
}
const v0 = (n, inside, bare) => {
  const u = n.u === 'number' ? '' : n.u === 'percent' ? '%' : n.u;
  if (n.v - n.v === 0) return `${numberText(n.v)}${u}`;
  const t = `${n.v !== n.v ? 'NaN' : n.v < 0 ? '-infinity' : 'infinity'}${u && ` * 1${u}`}`;
  return !inside ? `calc(${t})` : bare || u === '' ? t : `(${t})`;
};
/** In the order in which sums and products are written, in the first unit of each kind. */
function sortedNode(n) {
  if (n.num === 'unit') return canonNode(n);
  const own = (x) => (x.num === 'negate' ? own(x.l[0]) : x.num === 'unit' ? (x.u === 'number' ? ' 0' : x.u === 'percent' ? ' 1' : x.u) : '~');
  let l = n.l.map(sortedNode);
  if (n.num === 'sum' || n.num === 'product') l = l.map((x, i) => [own(x), i, x]).sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : a[1] - b[1])).map((x) => x[2]);
  if (n.num === 'sum') l = l.map((x, i) => (i === 0 && x.num === 'negate' && x.l[0].num === 'unit' ? unitNode(-x.l[0].v, x.l[0].u) : i > 0 && x.num === 'unit' && x.v < 0 ? { num: 'negate', l: [unitNode(-x.v, x.u)] } : x));
  return { ...n, l, self: undefined, array: undefined };
}
/** A calculation as it is written back: worked out as far as it goes. `computed` = a plain number if it comes to one. Null = wrong. */
function mathText(t, computed = false, k = '') {
  const n = readNumber(t);
  if (n === null) return null;
  if (n === undefined) return tidyCss(t);
  const f = foldNode(n);
  if (f.num !== 'unit') { const x = numText(sortedNode(f)); return f.num === 'fn' && f.l.length > 0 && !computed && /^calc\(/i.test(t) ? `calc(${x})` : x; }
  if (!computed) return f.v - f.v === 0 ? `calc(${numText(f)})` : numText(f);
  if (f.v - f.v !== 0) return numText(unitNode(f.v !== f.v ? 0 : f.v < 0 ? -33554400 : 33554400, f.u));
  return numText(k === '' ? f : inGrammar(k, grammarOf(k)?.words, f));
}
/** A computed number as its property takes it. */
function inGrammar(k, w, n) {
  if (n.num !== 'unit' || !w) return n;
  const short = /opacity$|^shape-image-threshold$/.test(k);
  if (n.u === 'percent' && short) n = unitNode(n.v / 100, 'number');
  const word = numberWords(n), least = word.every((x) => !w.has(x)) && word.some((x) => w.has(`${x}+`));
  if (least && n.v < 0) n = unitNode(0, n.u);
  if (n.u === 'number' && /^stroke-(?:dash|width)/.test(k)) n = unitNode(n.v, 'px');
  if (n.u === 'number') {
    if (short) n = unitNode(Math.min(1, Math.max(0, n.v)), 'number');
    if (!w.has('num') && !w.has('num+') && (w.has('int') || w.has('int+'))) n = unitNode(Math.max(w.has('int') ? -Infinity : 1, Math.floor(n.v + 0.5)), 'number');
  }
  return n;
}
const HAS_MATH = /(?:^|[^\w-])(?:calc|min|max|clamp|round|mod|rem|a?sin|a?cos|a?tan2?|pow|sqrt|hypot|log|exp|abs|sign|progress|-webkit-calc)\(/i;
/** The calculations inside a function (`rotate(calc(1turn / 4))`) or a whole value; null = one of them is wrong. */
function mathInside(t, computed, k = '') {
  if (!HAS_MATH.test(t)) return t;
  let out = '', gap = false;
  for (const p of cssParts(t) ?? []) {
    if (p === ',') { out += ', '; gap = false; continue; }
    let x = p;
    if (p !== '/' && p[0] !== '"' && p[0] !== "'" && HAS_MATH.test(p)) {
      if (MATH.test(p)) x = mathText(p, computed, k);
      else if (p.endsWith(')') && !COLOR_FN.test(p) && !/^url\(/i.test(p)) { const i = p.indexOf('('), m = mathInside(p.slice(i + 1, -1), computed); x = m === null ? null : `${p.slice(0, i + 1)}${m})`; }
      if (x === null) return null;
    }
    out += (gap ? ' ' : '') + x;
    gap = true;
  }
  return out;
}

/** Cuts a value into its parts (spaces, `,` and `/` outside brackets); null = not well formed. */
function cssParts(v) {
  const out = [];
  let i = 0, start = -1;
  const end = () => { if (start >= 0) { out.push(v.slice(start, i)); start = -1; } };
  const stack = [];
  for (; i < v.length; i++) {
    const c = v[i];
    if (c === '\\') {
      if (start < 0) start = i;
      // (A hex escape takes up to six digits and the one space after them: CSS Syntax 3, 4.3.7.)
      let n = 0;
      while (n < 6 && /[0-9a-f]/i.test(v[i + 1] ?? '')) { i++; n++; }
      if (n === 0) i++; else if (/[ \t\n\f]/.test(v[i + 1] ?? '')) i++; else if (v[i + 1] === '\r') i += v[i + 2] === '\n' ? 2 : 1;
      continue;
    }
    if (c === '"' || c === "'") {
      if (start < 0) start = i;
      for (i++; i < v.length && v[i] !== c; i++) { if (v[i] === '\n') return null; if (v[i] === '\\') i++; }
      if (i >= v.length) { v += c; i = v.length - 1; }
      continue;
    }
    if (c === '/' && v[i + 1] === '*') { if (stack.length === 0) end(); const e = v.indexOf('*/', i + 2); if (e < 0) { i = v.length; break; } if (stack.length) { v = v.slice(0, i) + v.slice(e + 2); i--; } else i = e + 1; continue; }
    if (c === '(' || c === '[' || c === '{') {
      if (start < 0) start = i;
      stack.push(c === '(' ? ')' : c === '[' ? ']' : '}');
      // url(…) without quotes
      if (c === '(' && /(?:^|[^\w-])url$/i.test(v.slice(Math.max(0, i - 4), i)) && !/^\s*["']/.test(v.slice(i + 1))) { const e = v.indexOf(')', i); if (e < 0) return null; i = e; stack.pop(); }
      continue;
    }
    if (c === ')' || c === ']' || c === '}') { if (stack.pop() !== c) return null; continue; }
    if (stack.length) continue;
    if (c === ' ' || c === '\t' || c === '\n' || c === '\r' || c === '\f') end();
    else if (c === ',' || c === '/') { end(); out.push(c); } else if (c === ';' || c === '!') return null;
    else if (start < 0) start = i;
  }
  while (stack.length) v += stack.pop();
  i = v.length;
  end();
  return out;
}
const cssNumber = (n) => { const x = +n; return Object.is(x, -0) ? '0' : Math.abs(x) >= 1e21 || (x !== 0 && Math.abs(x) < 1e-6) ? n : `${Number.isInteger(x) ? x : +x.toPrecision(6)}`; };
const cssString = (t) => `"${t.replace(/["\\]/g, '\\$&').replace(/[\x01-\x1f\x7f]/g, (c) => `\\${c.charCodeAt(0).toString(16)} `)}"`;
/** What is between the quotes, with what the author wrote by number (`\\f112`). */
const unquoted = (t) => (t.includes('\\') ? t.slice(1, -1).replace(/\\(?:([0-9a-f]{1,6})(?:\r\n|[ \t\r\n\f])?|\r\n|([^]))/gi, (_, h, c) => { if (h === undefined) return c === undefined || c === '\n' || c === '\f' || c === '\r' ? '' : c; const n = parseInt(h, 16); return n === 0 || n > 0x10ffff || (n >= 0xd800 && n <= 0xdfff) ? '\ufffd' : String.fromCodePoint(n); }) : t.slice(1, -1));
function cssUrl(t) {
  const m = /^url\(\s*(?:"((?:[^"\\]|\\.)*)"|'((?:[^'\\]|\\.)*)'|([^\s"'()]*))\s*\)$/is.exec(t);
  return m === null ? t : `url(${cssString((m[1] ?? m[2] ?? m[3]).replace(/\\([^0-9a-f\n])/gi, '$1'))})`;
}
/** What only the page can work out: sizes of letters and windows, places among siblings, variables. */
const NEEDS_PAGE = /\d(?:r?(?:em|ex|ch|cap|ic|lh)|[sld]?v(?:w|h|i|b|min|max)|cq(?:w|h|i|b|min|max))\b|sibling-|(?:var|attr|env|if|random)\(/;
/** A colour as it is read back, or null. */
function cssColor(t) {
  const l = lower(t);
  if (l === 'currentcolor' || l === 'transparent' || SYSTEM_COLORS.has(l)) return l;
  const made = /^(?:color-mix|light-dark|contrast-color|alpha)\(|^[a-z]+\(\s*from\s/.test(l);
  if (!made && COLOR_FN.test(l) && HAS_MATH.test(l) && !HAS_VAR.test(l)) { const i = l.indexOf('('), m = mathInside(l.slice(i + 1, l.endsWith(')') ? -1 : undefined), true); if (m === null) return null; if (!HAS_MATH.test(m)) return cssColor(`${l.slice(0, i + 1)}${m})`); }
  if (!COLOR_FN.test(l) && l[0] !== '#' && !/^[a-z]+$/.test(l)) return null;
  const c = hCColor(l, 0, 0, 0, 1);
  if (c === null ? made && NEEDS_PAGE.test(l) : made) return madeColor(l);
  if (c === null) return NEEDS_PAGE.test(l) || l.startsWith('device-cmyk(') ? tidyCss(l) : null;
  if (/^[a-z]+$/.test(l)) return l;
  const text = c[c.length - 1];
  return text[0] === '#' ? `rgb(${[1, 3, 5].map((i) => parseInt(text.slice(i, i + 2), 16)).join(', ')})` : text;
}
/** A colour made from others, as it is written back: what it is made from in its short form. */
function madeColor(l) {
  const i = l.indexOf('('), name = l.slice(0, i).replace(/^(rgb|hsl)a$/, '$1'), parts = cssParts(l.slice(i + 1, l.endsWith(')') ? -1 : undefined)) ?? [], own = (t) => cssColor(t) ?? tidyCss(t);
  const said = (t) => { const [k, x] = cssPart(t); return k === 'num' || k === 'pct' || k === 'angle' ? x : own(t); };
  if (name === 'color-mix') {
    const list = layersOf(parts) ?? [], how = list[0]?.[0] === 'in' ? list.shift().slice(1) : [];
    if (how[1] === 'shorter') how.length = 1;
    if (how[0] === 'xyz') how[0] = 'xyz-d65';
    const all = list.map((x) => (x.length < 2 ? [own(x[0]), null] : cssPart(x[0])[0] === 'pct' || /^calc/.test(x[0]) ? [own(x[1]), x[0]] : [own(x[0]), x[1]]));
    const plain = all.every((x) => x[1] === null || !x[1].includes('(')), sum = all.reduce((a, x) => a + (x[1] === null ? 0 : parseFloat(x[1])), 0), open = all.filter((x) => x[1] === null).length;
    if (plain && open > 0 && open < all.length) for (const x of all) x[1] ??= `${cssNumber(`${Math.max(0, 100 - sum) / open}`)}%`;
    if (plain && all.length === 2 && all.every((x) => parseFloat(x[1]) === 50)) for (const x of all) x[1] = null;
    return `color-mix(${how.length && how.join(' ') !== 'oklab' ? `in ${how.join(' ')}, ` : ''}${all.map(([c, p]) => (p === null ? c : `${c} ${p.includes('(') ? tidyCss(p) : cssPart(p)[1]}`)).join(', ')})`;
  }
  return `${name}(${parts.map((t) => (t === ',' || t === '/' ? t : said(t))).join(' ').replace(/ ,/g, ',')})`;
}
/** One kind of spaces, after every comma one. */
function tidyCss(t) {
  let out = '', quote = '';
  for (let i = 0; i < t.length; i++) {
    const c = t[i];
    if (quote) { out += c; if (c === '\\') out += t[++i] ?? ''; else if (c === quote) quote = ''; continue; }
    if (c === '"' || c === "'") { quote = c; out += c; continue; }
    if (c === '/' && t[i + 1] === '*') { const e = t.indexOf('*/', i + 2); i = e < 0 ? t.length : e + 1; continue; }
    if (/\s/.test(c)) { if (!/[\s(,]$/.test(out) && !/^\s*(?:[),]|$)/.test(t.slice(i))) out += ' '; continue; }
    out += c;
    if (c === ',' && !/^\s*$/.test(t.slice(i + 1))) out += ' ';
  }
  return out.trim();
}
/** What one part is, written as it is read back: [type, text]. */
/** What a `0` without a unit means in a function: "px", "deg", or (undefined) itself. */
const ZERO_IN = new Map([...'translate translatex translatey translatez translate3d perspective blur drop-shadow inset rect xywh circle ellipse polygon minmax fit-content repeat linear-gradient radial-gradient repeating-linear-gradient repeating-radial-gradient'.split(' ').map((f) => [f, 'px']),
  ...'rotate rotatex rotatey rotatez rotate3d skew skewx skewy hue-rotate conic-gradient repeating-conic-gradient'.split(' ').map((f) => [f, 'deg'])]);
/** A function with its zeros written as lengths or angles ("translate(0, 0)" → "translate(0px, 0px)"). */
function zerosIn(name, t) {
  if (!/[( ]0[), ]/.test(t) && name !== 'drop-shadow') return t;
  const unit = ZERO_IN.get(name), parts = unit === undefined || !t.endsWith(')') ? null : cssParts(t.slice(name.length + 1, -1));
  if (parts === null) return t;
  if (name === 'drop-shadow') { const x = shadowText(parts, 3, false); return x === null ? t : `${name}(${x})`; }
  let out = '', commas = 0, place = false;
  for (const p of parts) {
    if (p === ',') { out += ','; commas++; place = false; continue; }
    if (p === '/') { out += ' /'; continue; }
    // (`at 0 0` is a place, also among angles; the numbers of `repeat` and of an axis are numbers.)
    if (/^at$/i.test(p)) place = true;
    const own = (name === 'repeat' && commas === 0) || (name === 'rotate3d' && commas < 3) || p !== '0';
    out += (out === '' ? '' : ' ') + (own ? (p.endsWith(')') && p[0] !== '"' && !MATH.test(p) ? cssPart(p)[1] : p) : `0${place ? 'px' : unit}`);
  }
  return `${t.slice(0, name.length)}(${out})`;
}
/** One shadow or a list of them, the color first and `inset` last; null = not shadows. */
function shadowText(parts, most, inset) {
  const out = [];
  for (const l of layersOf(parts) ?? [[]]) {
    let color = '', inside = '';
    const sizes = [];
    for (const p of l) {
      const [type, text] = cssPart(p), c = type === 'ident' || type === 'colorfn' || p[0] === '#' ? cssColor(p) : null;
      if (c !== null) { if (color !== '') return null; color = c; if (sizes.length) sizes.end = true; } else if (inset && type === 'ident' && lower(text) === 'inset') { if (inside !== '') return null; inside = 'inset'; if (sizes.length) sizes.end = true; } else if (type === 'len' || (type === 'math' && !text.includes('%')) || text === '0') { if (sizes.end) return null; sizes.push(text === '0' ? '0px' : text); } else return null;
    }
    if (sizes.length < 2 || sizes.length > most || /^-/.test(sizes[2] ?? '')) return null;
    out.push([color, ...sizes, inside].filter((x) => x !== '').join(' '));
  }
  return out.join(', ');
}
const FUNCTION_NAMES = { __proto__: null, translatex: 'translateX', translatey: 'translateY', translatez: 'translateZ', rotatex: 'rotateX', rotatey: 'rotateY', rotatez: 'rotateZ', scalex: 'scaleX', scaley: 'scaleY', scalez: 'scaleZ', skewx: 'skewX', skewy: 'skewY' };
/** The numbers inside a function, as they are written back. */
const numbersIn = (t) => (/\.\d/.test(t) && !/["']|url\(|\b(?:path|var|env|attr)\(/.test(t) ? t.replace(/(^|[\s(,/*+-])((?:\d*\.\d+)(?:e[+-]?\d+)?)(?=[a-z%]|[\s),/]|$)/gi, (_, a, n) => a + cssNumber(n)) : t);
/** A gradient that goes down does not say so. */
const shorter = (name, t) => {
  if (name === 'counter' || name === 'counters') return t.replace(/, decimal\)$/i, ')');
  if (!name.endsWith('gradient') || name.startsWith('-')) return t;
  const args = layersOf(cssParts(t.slice(name.length + 1, -1)) ?? []);
  if (args === null) return t;
  const l = args.map((a) => a.map((p) => ((p[0] === '#' || COLOR_FN.test(p) || /^[a-z]+$/i.test(p)) && !/^(?:to|at|in|from|top|left|right|bottom|center|circle|ellipse|closest-side|farthest-side|closest-corner|farthest-corner|none)$/i.test(p) ? cssColor(p) ?? p : p)).join(' '));
  if (name.endsWith('linear-gradient') && /^(?:180deg|to bottom)$/.test(l[0])) l.shift();
  return `${name}(${l.join(', ')})`;
};
/** A `cubic-bezier()` is written with six digits, but it moves with all of them (as a browser keeps the numbers it read):
 * the written text → the numbers as they came. */
const EXACT_EASINGS = new Map();
function keepExact(t, text) {
  const n = /^cubic-bezier\(([^()]*)\)$/i.exec(t)?.[1].split(',').map((x) => +asciiTrim(x));
  if (n === undefined || n.length !== 4 || !n.every(Number.isFinite) || n.every((x) => `${x}` === cssNumber(`${x}`))) return;
  if (EXACT_EASINGS.size > 256) EXACT_EASINGS.clear();
  EXACT_EASINGS.set(lower(text).replace(/\s+/g, ''), n);
}
function cssPart(t) {
  const c = t[0];
  if (c === '"' || c === "'") return ['string', c === '"' && !t.includes('\\') ? t : cssString(unquoted(t))];
  const n = CSS_NUMBER.exec(t);
  if (n !== null) {
    const unit = lower(t.slice(n[0].length)), v = cssNumber(n[0]);
    if (unit === '') return ['num', v];
    if (unit === '%') return ['pct', `${v}%`];
    if (LENGTHS.has(unit)) return ['len', `${v}${unit === 'q' ? 'q' : unit}`];
    if (unit === 's' || unit === 'ms') return ['time', `${v}${unit}`];
    if (/^(?:deg|rad|grad|turn)$/.test(unit)) return ['angle', `${v}${unit}`];
    if (unit === 'fr') return ['fr', `${v}${unit}`];
    return ['other', `${v}${unit}`];
  }
  if (/^url\(/i.test(t)) return ['url', cssUrl(t)];
  if (t.endsWith(')')) {
    if (MATH.test(t)) { const x = mathText(t); return x === null ? ['wrong', t] : ['math', x]; }
    const l = lower(t.slice(0, t.indexOf('('))), name = Object.hasOwn(FUNCTION_NAMES, l) ? FUNCTION_NAMES[l] : l, text = shorter(l, numbersIn(zerosIn(l, tidyCss(`${l}${t.slice(l.length)}`)))).replace(l, name);
    if (l === 'cubic-bezier') keepExact(t, text);
    return [IMAGE_FN.test(t) ? 'image' : COLOR_FN.test(t) ? 'colorfn' : 'fn', text];
  }
  return [/^-?-?[a-z_\u0080-\uffff\\][\w\u0080-\uffff\\-]*$/i.test(t) || /\\/.test(t) ? 'ident' : 'other', t];
}
const grammars = new Map(), NOTHING = [false, false];
function grammarOf(k) {
  let g = grammars.get(k);
  if (g === undefined) {
    const text = GRAMMAR.get(k);
    if (text === undefined) return null;
    const words = text.split(' '), count = /\{(\d+),(\d+)\}/.exec(text);
    const w = new Set(words);
    const takes = (kind) => [w.has(kind), w.has(kind) || w.has(`${kind}+`)], len = takes('len'), pct = takes('pct'), time = takes('time'), num = takes('num');
    g = {
      any: text === 'any', banned: k === 'container-name' ? new Set(['and', 'or', 'not']) : undefined, list: w.has('#'), least: count ? +count[1] : 1, most: count ? +count[2] : 1, words: w,
      quick: (unit, minus) => (unit === undefined ? num : unit === '%' ? pct : unit === 's' || unit === 'ms' ? time : unit === 'deg' ? NOTHING : len)[minus ? 0 : 1],
    };
    grammars.set(k, g);
  }
  return g;
}
/** One part as the grammar takes it, or null. */
/** An image as it is written back (CSS Images 3 and 4): gradients and `cross-fade()` checked by their grammar, without
 * what goes without saying; `light-dark()` of two images. null = wrong. What is not checked here stays as it is. */
const GRADIENT_NAME = /^((?:repeating-)?(linear|radial|conic)-gradient)\(/i;
const GRADIENT_WORDS = /^(?:to|at|in|from|top|left|right|bottom|center|circle|ellipse|closest-side|farthest-side|closest-corner|farthest-corner|none|shorter|longer|increasing|decreasing|hue|x-start|x-end|y-start|y-end)$/i;
/** `image-set()` as it is written back (CSS Images 4, 2.2): each option an image or a string (as `url()`), then a resolution
 * (`1x` if none) and `type()`, in that order; `-webkit-image-set()` is the same function. null = wrong. */
function imageSetChecked(t, image, el = null) {
  if (/light-dark\(/i.test(t)) return null;
  const args = layersOf(cssParts(t.slice(t.indexOf('(') + 1, -1)) ?? []);
  if (args === null || args.length === 0) return null;
  const out = [];
  for (const a of args) {
    if (a.length === 0 || a.length > 3) return null;
    const [kind, text] = cssPart(a[0]);
    const img = kind === 'string' ? `url(${text})` : kind === 'url' ? text : kind === 'image' && !/^(?:-webkit-)?image-set\(/i.test(a[0]) ? image(a[0]) : null;
    if (img === null) return null;
    let res = null, type = null;
    for (const p of a.slice(1)) {
      if (/^type\(/i.test(p) && p.endsWith(')') && type === null) {
        const inner = cssParts(p.slice(5, -1)) ?? [];
        if (inner.length !== 1 || cssPart(inner[0])[0] !== 'string') return null;
        type = `type(${cssPart(inner[0])[1]})`;
        continue;
      }
      if (res !== null) return null;
      const [k, x] = cssPart(p);
      if (k === 'other' && /^[\d.+-]/.test(x) && /(?:x|dppx|dpi|dpcm)$/i.test(x)) {
        if (parseFloat(x) < 0) return null;
        res = lower(x);
      } else if (k === 'math' && /(?:x|dppx|dpi|dpcm)\b/i.test(p)) res = x;
      else return null;
    }
    // (As computed, for an element: the gradients worked out, the resolution in `dppx`.)
    const shown = el !== null && GRADIENT_NAME.test(img) ? gradientComputed(el, img) ?? img : img;
    const r = el === null || res === null || /^[a-z-]+\(/i.test(res) ? res ?? (el === null ? '1x' : '1dppx') : imageSetComputed(el, ` ${res}`).trim();
    out.push([shown, r, type].filter((x) => x !== null).join(' '));
  }
  return `image-set(${out.join(', ')})`;
}
function imageChecked(t) {
  if (/\b(?:var|env|attr)\(/i.test(t)) return t;
  const isColor = (p) => !GRADIENT_WORDS.test(p) && (p[0] === '#' || COLOR_FN.test(p) || (/^[a-z-]+$/i.test(p) && cssColor(p) !== null));
  const image = (p) => { const [type, text] = cssPart(p); return type === 'url' ? text : type === 'image' ? imageChecked(text) : null; };
  if (/^light-dark\(/i.test(t)) {
    const args = layersOf(cssParts(t.slice(11, -1)) ?? []);
    if (args === null || args.length !== 2 || args.some((a) => a.length !== 1)) return null;
    const x = args.map(([p]) => (lower(p) === 'none' ? 'none' : image(p)));
    return x.includes(null) ? null : `light-dark(${x.join(', ')})`;
  }
  if (/^(?:-webkit-)?image-set\(/i.test(t)) return imageSetChecked(t, image);
  if (/^cross-fade\(/i.test(t)) {
    const args = layersOf(cssParts(t.slice(11, -1)) ?? []);
    if (args === null) return null;
    const out = [];
    for (const a of args) {
      const pct = a.filter((p) => cssPart(p)[0] === 'pct'), rest = a.filter((p) => cssPart(p)[0] !== 'pct');
      if (pct.length > 1 || rest.length !== 1) return null;
      const n = pct.length ? parseFloat(pct[0]) : 0;
      if (n < 0 || n > 100) return null;
      const x = isColor(rest[0]) ? cssColor(rest[0]) ?? rest[0] : image(rest[0]);
      if (x === null) return null;
      out.push(pct.length ? `${x} ${pct[0]}` : x);
    }
    return `cross-fade(${out.join(', ')})`;
  }
  const m = GRADIENT_NAME.exec(t);
  if (m === null) return t;
  const kind = lower(m[2]), args = layersOf(cssParts(t.slice(m[0].length, -1)) ?? []);
  if (args === null) return null;
  let head = null, stops = args;
  if (!args[0].some(isColor)) { head = args[0]; stops = args.slice(1); }
  if (stops.length === 0) return null;
  // The stops: a colour with at most two places, and between two of them at most one hint (a place alone).
  const place = (p) => { const [type, text] = cssPart(p); return p === '0' || type === 'pct' || (kind === 'conic' ? type === 'angle' : type === 'len') || (type === 'math' && (kind === 'conic' ? !/\d(?:px|em|rem|vw|vh)\b/.test(text) : !/(?:deg|rad|grad|turn)\b/.test(text))); };
  let hint = true;
  for (let i = 0; i < stops.length; i++) {
    const s = stops[i], colors = s.filter(isColor).length;
    if (colors === 0) { if (s.length !== 1 || !place(s[0]) || hint || i === stops.length - 1) return null; hint = true; continue; }
    if (colors !== 1 || s.length > 3 || !s.every((p) => isColor(p) || place(p))) return null;
    hint = false;
  }
  let said = '';
  if (head !== null) {
    // (`in <colour space> [<hue> hue]?` may stand before or after the rest.)
    const into = head.findIndex((p) => lower(p) === 'in');
    let space = [], rest = head;
    if (into >= 0) {
      const n = head[into + 2] !== undefined && /^(?:shorter|longer|increasing|decreasing)$/i.test(head[into + 2]) && lower(head[into + 3] ?? '') === 'hue' ? 4 : 2;
      if (head[into + 1] === undefined || cssPart(head[into + 1])[0] !== 'ident') return null;
      space = head.slice(into, into + n); rest = [...head.slice(0, into), ...head.slice(into + n)];
      if (into > 0 && into + n < head.length) return null;
    }
    const words = [];
    const lp = (p, positive) => { const [type, text] = cssPart(p); if (p === '0') return '0px'; if (type !== 'len' && type !== 'pct' && type !== 'math') return null; return positive && text[0] === '-' ? null : text; };
    if (kind === 'linear') {
      if (rest.length && lower(rest[0]) === 'to') {
        const w = rest.slice(1).map(lower), h = w.filter((x) => x === 'left' || x === 'right'), v = w.filter((x) => x === 'top' || x === 'bottom');
        if (w.length < 1 || w.length > 2 || h.length > 1 || v.length > 1 || h.length + v.length !== w.length) return null;
        const dir = `to ${[...h, ...v].join(' ')}`;
        if (dir !== 'to bottom' || space.length) words.push(dir);
      } else if (rest.length === 1) {
        const [type, text] = cssPart(rest[0]);
        if (!(type === 'angle' || rest[0] === '0' || (type === 'math' && /(?:deg|rad|grad|turn)\b/.test(text)))) return null;
        if (text !== '180deg' || space.length) words.push(rest[0] === '0' ? '0deg' : text);
      } else if (rest.length) return null;
    } else {
      const at = rest.findIndex((p) => lower(p) === 'at'), before = at < 0 ? rest : rest.slice(0, at), where = at < 0 ? null : rest.slice(at + 1);
      if (where !== null && (where.length === 0 || readPosition(where) === null)) return null;
      if (kind === 'radial') {
        const shapes = before.filter((p) => /^(?:circle|ellipse)$/i.test(p)).map(lower), extents = before.filter((p) => /^(?:closest|farthest)-(?:side|corner)$/i.test(p)).map(lower), sizes = before.filter((p) => !/^(?:circle|ellipse|(?:closest|farthest)-(?:side|corner))$/i.test(p));
        if (shapes.length > 1 || extents.length > 1 || (extents.length && sizes.length) || sizes.length > 2) return null;
        const v = sizes.map((p) => lp(p, true));
        if (v.includes(null)) return null;
        const shape = shapes[0] ?? (v.length === 1 ? 'circle' : 'ellipse');
        if (shape === 'circle' && (v.length > 1 || (v.length === 1 && cssPart(sizes[0])[0] === 'pct'))) return null;
        if (shape === 'ellipse' && v.length === 1) return null;
        if (v.length) words.push(...v); else { if (shape === 'circle') words.push('circle'); if (extents.length && extents[0] !== 'farthest-corner') words.push(extents[0]); }
      } else {
        const from = before.findIndex((p) => lower(p) === 'from');
        if ((from < 0 && before.length) || (from >= 0 && (from !== 0 || before.length !== 2))) return null;
        if (from >= 0) { const [type, text] = cssPart(before[1]); if (!(type === 'angle' || before[1] === '0' || (type === 'math' && /(?:deg|rad|grad|turn)\b/.test(text)))) return null; words.push(`from ${before[1] === '0' ? '0deg' : text}`); }
      }
      if (where !== null) words.push(`at ${where.join(' ')}`);
    }
    if (space.length) words.push(space.map(lower).join(' '));
    said = words.join(' ');
  }
  return `${m[1].toLowerCase()}(${[...(said ? [said] : []), ...stops.map((s) => s.join(' '))].join(', ')})`;
}
function takePart(g, t) {
  let [type, text] = cssPart(t);
  const w = g.words;
  if ((type === 'fn' || type === 'image') && HAS_MATH.test(text)) { text = mathInside(text); if (text === null) return null; }
  if (w.has('image') && (type === 'image' || (type === 'colorfn' && /^light-dark\(/i.test(text)))) return imageChecked(text);
  if (type === 'ident') {
    const l = lower(text);
    if (w.has(l) && !/^(?:any|len|pct|num|int|time|angle|color|url|image|string|ident|fn|fr)$/.test(l)) return l;
    if (w.has(`=${l}`)) return l;
    if (w.has('color')) { const c = cssColor(text); if (c !== null) return c; }
    return w.has('ident') && l !== 'default' && !(g.banned?.has(l)) ? text : null;
  }
  if (type === 'math') {
    const n = readNumber(t), kinds = n === undefined ? ['len', 'pct', 'num', 'time', 'angle', 'fr'] : n === null ? [] : numberWords(n);
    // (A length with percentages needs both.)
    if (n && kinds.length === 2 && !w.has('pct') && !w.has('pct+')) return w.has('fn') ? text : null;
    const fits = (x) => w.has(x) || w.has(`${x}+`) || (x === 'num' && (w.has('int') || w.has('int+')));
    return (n ? kinds.length > 0 && kinds.every(fits) : kinds.some(fits)) || (w.has('fn') && n !== null) ? text : null;
  }
  if (type === 'len' || type === 'pct' || type === 'time' || type === 'angle' || type === 'fr') return w.has(type) || (w.has(`${type}+`) && (text[0] !== '-')) ? text : null;
  if (type === 'num') {
    if (w.has('num') || (w.has('num+') && text[0] !== '-')) return text;
    if (text === '0' && (w.has('len') || w.has('len+'))) return '0px';
    return /^[+-]?\d+$/.test(t) && (w.has('int') || (w.has('int+') && +text > 0)) ? text : null;
  }
  if (type === 'colorfn' || t[0] === '#') return w.has('color') ? cssColor(t) : null;
  return w.has(type) || (type === 'image' && w.has('fn')) ? text : null;
}
/** CSS Gaps 1: the rules in gaps take lists, `[ <one> | repeat( <integer [1,∞]> , <one># ) ]#`, with at most one
 * `repeat( auto , <one># )` among them. */
const GAP_LIST = /^(?:column|row)-rule-(?:width|color|style)$/;
/** The items of a list cut at its commas, as parts; null = an item is empty. */
function gapItems(v) {
  const parts = cssParts(v);
  if (parts === null) return null;
  const out = [[]];
  for (const p of parts) { if (p === ',') out.push([]); else out.at(-1).push(p); }
  return out.some((x) => x.length === 0) ? null : out;
}
/** `repeat( n , … )` → [count, its items as parts]; null when the item is not one. */
function gapRepeat(item) {
  if (item.length !== 1 || !/^repeat\(/i.test(item[0]) || !item[0].endsWith(')')) return null;
  const inner = gapItems(item[0].slice(7, -1));
  if (inner === null || inner.length < 2 || inner[0].length !== 1) return undefined;
  let n = lower(inner[0][0]);
  if (n !== 'auto') {
    if (/^\+?\d+$/.test(n)) n = `${+n}`;
    else if (MATH.test(n)) { const x = mathInside(n, true, ''); if (x === null || !/^\d+$/.test(x)) return undefined; if (+x < 1) return undefined; n = mathInside(n) ?? n; return [n, inner.slice(1)]; }
    else return undefined;
    if (+n < 1) return undefined;
  }
  return [n, inner.slice(1)];
}
/** A list of the rules in gaps as it is read back; undefined = a single value (the usual way), null = not one. */
function gapListValue(k, v) {
  const items = gapItems(v);
  if (items === null) return null;
  if (items.length === 1 && gapRepeat(items[0]) === null) return undefined;
  const one = (x) => { if (x.length !== 1 || /^repeat\(/i.test(x[0])) return null; const t = longhandValue(k, x[0]); return t === null || WIDE.has(t) ? null : t; };
  let autos = 0;
  const out = [];
  for (const item of items) {
    const r = gapRepeat(item);
    if (r === undefined) return null;
    if (r === null) { const t = one(item); if (t === null) return null; out.push(t); continue; }
    if (r[0] === 'auto' && ++autos > 1) return null;
    const l = r[1].map(one);
    if (l.includes(null)) return null;
    out.push(`repeat(${r[0]}, ${l.join(', ')})`);
  }
  return out.join(', ');
}
/** `column-rule`, `row-rule`: a list of `<width> || <style> || <color>`, with repeats as in the longhands → [width, style, color]. */
function gapRuleRead(parts, v) {
  const items = gapItems(v);
  if (items === null) return null;
  const P = ['column-rule-width', 'column-rule-style', 'column-rule-color'], out = [[], [], []];
  const rule = (x) => { if (x.some((t) => WIDE.has(lower(t)) || /^repeat\(/i.test(t))) return null; const l = readMixed(P, x); return l === null || l.includes(null) || l.includes(undefined) ? null : l; };
  let autos = 0;
  for (const item of items) {
    const r = gapRepeat(item);
    if (r === undefined) return null;
    if (r === null) { const l = rule(item); if (l === null) return null; l.forEach((t, i) => out[i].push(t)); continue; }
    if (r[0] === 'auto' && ++autos > 1) return null;
    const l = r[1].map(rule);
    if (l.includes(null)) return null;
    for (let i = 0; i < 3; i++) out[i].push(`repeat(${r[0]}, ${l.map((x) => x[i]).join(', ')})`);
  }
  return out.map((x) => x.join(', '));
}
/** The three longhands put back together; '' when their lists are not alike. */
function gapRuleWrite([w, s, c]) {
  const P = ['column-rule-width', 'column-rule-style', 'column-rule-color'];
  const tree = (t) => { const items = gapItems(t); if (items === null) return null; const out = []; for (const item of items) { const r = gapRepeat(item); if (r === undefined) return null; out.push(r === null ? (item.length === 1 ? item[0] : null) : [r[0], r[1].map((x) => (x.length === 1 ? x[0] : null))]); } return out; };
  const [a, b, d] = [w, s, c].map(tree);
  if (a === null || b === null || d === null || a.length !== b.length || a.length !== d.length) return '';
  const leaf = (x, y, z) => { const l = [x, y, z], kept = l.filter((t, i) => t !== INITIAL.get(P[i])); return kept.length ? kept.join(' ') : x; };
  const out = [];
  for (let i = 0; i < a.length; i++) {
    const x = a[i], y = b[i], z = d[i];
    if (typeof x === 'string' && typeof y === 'string' && typeof z === 'string') { out.push(leaf(x, y, z)); continue; }
    if (!Array.isArray(x) || !Array.isArray(y) || !Array.isArray(z) || x[0] !== y[0] || x[0] !== z[0] || x[1].length !== y[1].length || x[1].length !== z[1].length) return '';
    out.push(`repeat(${x[0]}, ${x[1].map((t, j) => leaf(t, y[1][j], z[1][j])).join(', ')})`);
  }
  return out.join(', ');
}
const INTRINSIC = /^contain-intrinsic-(?:width|height|block-size|inline-size)$/;
/** CSS Borders 4: the shape of a corner, `<corner-shape-value>`; each word is a `superellipse()`. */
const CORNER_SHAPE = /^corner-(?:top|bottom|start|end)-(?:left|right|start|end)-shape$/;
const CORNER_WORDS = { round: '1', scoop: '-1', bevel: '0', notch: '-infinity', square: 'infinity', squircle: '2' };
/** One shape as it is written back (the word itself, the number of `superellipse()` as a number); null = not one. */
function cornerShapeValue(v) {
  const l = cssParts(v);
  if (l === null || l.length !== 1) return null;
  const t = l[0], w = lower(t);
  if (Object.hasOwn(CORNER_WORDS, w)) return w;
  const m = /^superellipse\(([\s\S]*)\)$/i.exec(t);
  if (m === null) return null;
  const a = cssParts(m[1]);
  if (a === null || a.length !== 1) return null;
  const x = lower(a[0]);
  if (x === 'infinity' || x === '-infinity') return `superellipse(${x})`;
  const [type, text] = cssPart(a[0]);
  if (type === 'num') return `superellipse(${text})`;
  if (type !== 'math') return null;
  const n = readNumber(a[0]), kinds = n ? numberWords(n) : [];
  return kinds.length === 1 && kinds[0] === 'num' ? `superellipse(${text})` : null;
}
/** The computed shape: always a `superellipse()`. */
function cornerShapeComputed(v) {
  const w = lower(v.trim());
  return Object.hasOwn(CORNER_WORDS, w) ? `superellipse(${CORNER_WORDS[w]})` : v;
}
/** CSS Sizing 4: `auto? [ none | <length [0,∞]> ]` (no percentages), or null. */
function intrinsicValue(l) {
  if (l.length < 1 || l.length > 2 || (l.length === 2 && lower(l[0]) !== 'auto')) return null;
  const last = l.at(-1), w = lower(last);
  const x = w === 'none' ? 'none' : w === 'auto' || cssPart(last)[0] === 'pct' ? null : longhandValue('column-width', last);
  return x === null ? null : l.length === 2 ? `auto ${x}` : x;
}
/** The parts of `box-shadow` and `border-clip` (CSS Borders 4) keep a `0` as it is written, as the other browsers do; a list of
 * colours is said in `rgb()`. */
const ZERO_KEPT = new Set(['box-shadow-offset', 'box-shadow-blur', 'box-shadow-spread', 'border-clip', 'box-shadow-color']);
let keepingZero = false;
function zeroKept(k, v, x) {
  const a = layersOf(cssParts(v) ?? []) ?? [], b = layersOf(cssParts(x) ?? []) ?? [];
  if (a.length !== b.length || a.some((l, i) => l.length !== b[i].length)) return x;
  if (k === 'box-shadow-color') return b.length > 1 ? b.map((l) => { const c = hCColor(l[0], 0, 0, 0, 1); return c === null || /currentcolor/i.test(l[0]) ? l[0] : rgbText(c.slice(0, 4)); }).join(', ') : x;
  return b.map((l, i) => l.map((t, j) => (/^[+-]?0*\.?0+$/.test(a[i][j]) && t === '0px' ? '0' : t)).join(' ')).join(', ');
}
/** The value of a longhand as it is read back, or null when it is not one. */
/** `container-type`: `normal`, or each of `[size | inline-size] || scroll-state || anchored` at most once; `container-name`:
 * `none`, or names (escapes kept) that are not `and`, `or`, `not`, `none` (CSS Conditional 5, 7.4). `undefined` = the grammar decides. */
function containerValue(k, v) {
  const l = cssParts(v);
  if (l === null || l.length === 0) return null;
  if (k === 'container-type') {
    const w = l.map(lower);
    if (w.length === 1 && w[0] === 'normal') return undefined;
    if (new Set(w).size !== w.length || w.includes('normal') || (w.includes('size') && w.includes('inline-size'))) return null;
    // (Written in the order of the grammar.)
    const order = ['size', 'inline-size', 'scroll-state', 'anchored'];
    return w.every((x) => order.includes(x)) ? order.filter((x) => w.includes(x)).join(' ') : undefined;
  }
  if (l.length === 1 && lower(l[0]) === 'none') return 'none';
  const name = /^(?:--|-?(?:[a-z_\u0080-\uffff]|\\[^\n]))(?:[\w\u0080-\uffff-]|\\[^\n])*$/i;
  return l.every((p) => name.test(p) && !/^(?:none|and|or|not|default|initial|inherit|unset|revert|revert-layer|revert-rule)$/i.test(p)) ? l.join(' ') : null;
}
/** The longhands of letters read after CSS Fonts 4 (what may stand together, the shortest writing); undefined = not here. */
const FONT_READ = new Set(['font-variant-ligatures', 'font-variant-numeric', 'font-variant-east-asian', 'font-variant-alternates', 'font-feature-settings', 'font-variation-settings', 'font-language-override', 'font-weight', 'font-style', 'font-size-adjust', 'font-synthesis', 'font-palette']);
const FONT_GROUPS = {
  'font-variant-ligatures': [['common-ligatures', 'no-common-ligatures'], ['discretionary-ligatures', 'no-discretionary-ligatures'], ['historical-ligatures', 'no-historical-ligatures'], ['contextual', 'no-contextual']],
  'font-variant-numeric': [['lining-nums', 'oldstyle-nums'], ['proportional-nums', 'tabular-nums'], ['diagonal-fractions', 'stacked-fractions'], ['ordinal'], ['slashed-zero']],
  'font-variant-east-asian': [['jis78', 'jis83', 'jis90', 'jis04', 'simplified', 'traditional'], ['full-width', 'proportional-width'], ['ruby']],
  'font-synthesis': [['weight'], ['style', 'oblique-only'], ['small-caps'], ['position']],
};
/** A 4-letter tag of OpenType (`"liga"`): what is between the quotes, or null. */
/** A number given by a function (`calc(2 * 3)`, `sign(1em - 1px)`, `sibling-index()`): its text, or null. */
const fontNumber = ([t, n]) => (t === 'math' && (mathOf(n)?.[1] === '' || (mathOf(n) === null && /\b(?:sign|sibling-index|sibling-count)\(/i.test(n))) ? n : t === 'fn' && /^sibling-(?:index|count)\(\)$/i.test(n) ? n : null);
const fontTag = (t, n = 4) => { if (!/^["']/.test(t)) return null; const x = unquoted(t); return x.length === n && /^[\x20-\x7e]+$/.test(x) ? x : null; };
function fontValue(k, v) {
  const parts = cssParts(v);
  if (parts === null || parts.length === 0) return null;
  const l = parts.map((x) => (x === ',' ? ',' : x)), typed = l.map((x) => (x === ',' ? [',', ','] : cssPart(x))), word = (i) => (typed[i][0] === 'ident' ? lower(typed[i][1]) : null);
  const alone = l.length === 1 ? word(0) : null;
  const groups = FONT_GROUPS[k];
  if (groups) {
    if (alone === 'normal' && k !== 'font-synthesis') return 'normal';
    if (alone === 'none' && (k === 'font-variant-ligatures' || k === 'font-synthesis')) return 'none';
    const got = [];
    for (let i = 0; i < l.length; i++) {
      const w = word(i), g = w === null ? -1 : groups.findIndex((x) => x.includes(w));
      if (g < 0 || got[g] !== undefined) return null;
      got[g] = w;
    }
    return got.filter((x) => x !== undefined).join(' ');
  }
  if (k === 'font-variant-alternates') {
    if (alone === 'normal') return 'normal';
    const order = ['stylistic', 'historical-forms', 'styleset', 'character-variant', 'swash', 'ornaments', 'annotation'], got = [];
    for (const [t, x] of typed) {
      const name = t === 'ident' ? lower(x) : t === 'fn' ? lower(x.slice(0, x.indexOf('('))) : null, at = order.indexOf(name);
      if (at < 0 || got[at] !== undefined || (t === 'ident') !== (name === 'historical-forms')) return null;
      if (t === 'ident') { got[at] = name; continue; }
      const args = x.slice(x.indexOf('(') + 1, -1).split(',').map((a) => a.trim());
      if (args.some((a) => !/^-?[a-z_\u0080-\uffff][\w\u0080-\uffff-]*$/i.test(a)) || (args.length > 1 && name !== 'styleset' && name !== 'character-variant')) return null;
      got[at] = `${name}(${args.join(', ')})`;
    }
    return got.filter((x) => x !== undefined).join(' ');
  }
  if (k === 'font-feature-settings' || k === 'font-variation-settings') {
    if (alone === 'normal') return 'normal';
    const out = [];
    let item = [];
    for (const x of [...typed, [',', ',']]) {
      if (x[0] !== ',') { item.push(x); continue; }
      const tag = item[0]?.[0] === 'string' ? fontTag(item[0][1]) : null;
      if (tag === null || item.length > 2) return null;
      const [t, n] = item[1] ?? [];
      if (k === 'font-feature-settings') {
        if (t === undefined || (t === 'ident' && lower(n) === 'on') || (t === 'num' && n === '1')) out.push(cssString(tag));
        else if (t === 'ident' && lower(n) === 'off') out.push(`${cssString(tag)} 0`);
        else if (t === 'num' && /^\d+$/.test(n)) out.push(`${cssString(tag)} ${n}`);
        else if (fontNumber([t, n]) !== null) out.push(`${cssString(tag)} ${n}`);
        else return null;
      } else if (t === 'num' || fontNumber([t, n]) !== null) out.push(`${cssString(tag)} ${n}`);
      else return null;
      item = [];
    }
    return out.join(', ');
  }
  if (k === 'font-language-override') {
    if (alone === 'normal') return 'normal';
    if (l.length !== 1 || typed[0][0] !== 'string') return null;
    const x = unquoted(l[0]);
    return x.length >= 1 && x.length <= 4 && /^[\x20-\x7e]+$/.test(x) && x.trim() !== '' ? cssString(x.trimEnd()) : null;
  }
  if (k === 'font-weight') {
    if (l.length !== 1) return null;
    if (['normal', 'bold', 'bolder', 'lighter'].includes(alone)) return alone;
    const [t, n] = typed[0];
    if (t === 'num') return +l[0] >= 1 && +l[0] <= 1000 ? n : null;
    return t === 'math' && mathOf(n)?.[1] === '' ? n : undefined;
  }
  if (k === 'font-style') {
    if (l.length === 1 && ['normal', 'italic', 'oblique', 'left', 'right'].includes(alone)) return alone;
    if (l.length !== 2 || word(0) !== 'oblique') return null;
    const [t, n] = typed[1];
    if (t === 'angle') { const d = parseFloat(n) * ({ deg: 1, grad: 0.9, rad: 180 / Math.PI, turn: 360 }[n.replace(/^[-+\d.e]+/i, '')] ?? NaN); return !(Math.abs(d) <= 90) ? null : d === 0 ? 'normal' : `oblique ${n}`; }
    return t === 'math' ? `oblique ${n}` : null;
  }
  if (k === 'font-size-adjust') {
    if (alone === 'none' || alone === 'from-font') return alone;
    const bases = ['ex-height', 'cap-height', 'ch-width', 'ic-width', 'ic-height'];
    let i = 0, basis = 'ex-height';
    if (l.length === 2) { if (!bases.includes(word(0))) return null; basis = word(0); i = 1; } else if (l.length !== 1) return null;
    const [t, n] = typed[i], w = word(i);
    const amount = w === 'from-font' ? w : t === 'num' && +n >= 0 ? n : fontNumber([t, n]);
    return amount === null ? null : basis === 'ex-height' ? amount : `${basis} ${amount}`;
  }
  if (k === 'font-palette') {
    if (l.length === 1 && l[0] === '--') return '--';
    if (l.length !== 1 || typed[0][0] !== 'ident') return typed.length === 1 && /^palette-mix\(/i.test(l[0]) && l[0].endsWith(')') ? paletteMix(l[0]) : null;
    return ['normal', 'light', 'dark'].includes(alone) ? alone : /^--/.test(l[0]) ? l[0] : null;
  }
  return undefined;
}
const MIX_RECT = new Set(['srgb', 'srgb-linear', 'display-p3', 'display-p3-linear', 'a98-rgb', 'prophoto-rgb', 'rec2020', 'lab', 'oklab', 'xyz', 'xyz-d50', 'xyz-d65']), MIX_POLAR = new Set(['hsl', 'hwb', 'lch', 'oklch']);
/** `palette-mix()` as it is written back (CSS Fonts 4, 9.3; like `color-mix()`), or null when it is not one. */
function paletteMix(t) {
  const inner = t.slice(t.indexOf('(') + 1, -1), list = layersOf(cssParts(inner) ?? []);
  if (list === null || list.length === 0 || list[0].length === 0) return null;
  let how = [];
  if (lower(list[0][0]) === 'in') {
    const w = list.shift().slice(1).map(lower);
    if (w.length === 0 || list.length === 0) return null;
    if (w[0] === 'xyz') w[0] = 'xyz-d65';
    if (MIX_RECT.has(w[0])) { if (w.length !== 1) return null; }
    else if (MIX_POLAR.has(w[0])) { if (w.length === 3 ? w[2] !== 'hue' || !['shorter', 'longer', 'increasing', 'decreasing'].includes(w[1]) : w.length !== 1) return null; if (w[1] === 'shorter') w.length = 1; }
    else return null;
    how = w;
  }
  const all = [];
  for (const x of list) {
    if (x.length > 2) return null;
    const kinds = x.map(cssPart), at = kinds.findIndex(([k]) => k === 'pct' || k === 'math');
    if (x.length === 2 && at < 0) return null;
    const name = x.length === 2 ? x[1 - at] : x[0], lw = lower(name);
    const palette = /^palette-mix\(/i.test(name) && name.endsWith(')') ? paletteMix(name) : ['normal', 'light', 'dark'].includes(lw) ? lw : /^--/.test(name) && cssPart(name)[0] === 'ident' ? name : null;
    if (palette === null) return null;
    let p = null;
    if (at >= 0) {
      const [k, v] = kinds[at];
      if (k === 'pct') { const n = parseFloat(v); if (!(n >= 0 && n <= 100)) return null; p = v; } else if (k === 'math') p = v; else return null;
    }
    all.push([palette, p]);
  }
  mixPercents(all);
  return `palette-mix(${how.length && how[0] !== 'oklab' ? `in ${how.join(' ')}, ` : ''}${all.map(([c, p]) => (p === null ? c : `${c} ${p}`)).join(', ')})`;
}
/** The percentages of a mix as they are written back: the missing ones share what is left; two halves, or one whole, are not said. */
function mixPercents(all) {
  if (!all.every((x) => x[1] === null || !x[1].includes('('))) return;
  const sum = all.reduce((a, x) => a + (x[1] === null ? 0 : parseFloat(x[1])), 0), open = all.filter((x) => x[1] === null).length;
  if (open > 0 && open < all.length) for (const x of all) x[1] ??= `${cssNumber(`${Math.max(0, 100 - sum) / open}`)}%`;
  if (all.length === 2 && all.every((x) => parseFloat(x[1]) === 50)) for (const x of all) x[1] = null;
  if (all.length === 1 && parseFloat(all[0][1]) === 100) all[0][1] = null;
}
/** `math-depth` (MathML Core, 3.3): `auto-add`, `add(<integer>)` or an `<integer>` (a calculation of numbers is one); null = wrong. */
function mathDepthValue(v) {
  const t = asciiTrim(v), w = lower(t);
  if (w === 'auto-add') return w;
  const whole = (x) => {
    x = asciiTrim(x);
    if (/^[+-]?\d+$/.test(x)) return `${+x}`;
    if (!MATH.test(x)) return null;
    const n = readNumber(x), ty = n ? numType(n) : null;
    return ty !== null && Object.keys(ty).every((k) => k === 'hint') && Object.keys(ty).length === 0 ? mathText(x) : null;
  };
  const add = /^add\(([\s\S]*)\)$/i.exec(t);
  if (add) { const l = cssParts(add[1]); if (l === null || l.includes(',')) return null; const n = whole(add[1]); return n === null ? null : `add(${n})`; }
  return whole(t);
}
/** A name of a family of several words may not hold a generic one (`cursive serif`): CSS Fonts 4, 4.1. (The reserved words may: `initial bongo`.) */
function familyWords(l) {
  for (const n of layersOf(l) ?? []) if (n.length > 1 && n.some((x) => cssPart(x)[0] === 'ident' && GENERIC.has(lower(x)))) return null;
  return fontFamily(l);
}
function longhandValue(k, v) {
  const l = lower(v);
  if (WIDE.has(l)) return l;
  if (FONT_READ.has(k) && !/\b(?:var|env|attr|if|inherit|random|random-item)\(/i.test(v)) { const x = fontValue(k, v); if (x !== undefined) return x; }
  if (k === 'math-depth' && !/\b(?:var|env|attr|if|inherit|random|random-item)\(/i.test(v)) return mathDepthValue(v);
  if (ZERO_KEPT.has(k) && !keepingZero && !/\b(?:var|env)\(/i.test(v)) { keepingZero = true; let x; try { x = longhandValue(k, v); } finally { keepingZero = false; } return x === null ? null : zeroKept(k, v, x); }
  if (GAP_LIST.test(k)) { const x = gapListValue(k, v); if (x !== undefined) return x; }
  if ((k === 'container-type' || k === 'container-name') && !/\b(?:var|env)\(/i.test(v)) { const x = containerValue(k, v); if (x !== undefined) return x; }
  const g = grammarOf(k);
  if (POSITIONED.has(k)) return placeValue(k, l, v);
  if (k === 'clip-path' || k === 'shape-outside' || k === 'offset-path') { const x = shapedValue(k, v); if (x !== undefined) return x; }
  if (k === 'border-shape' && !/\b(?:var|env)\(/i.test(v)) return borderShapeValue(v);
  if (k === 'box-shadow' || k === 'text-shadow') { const s = l === 'none' ? null : cssParts(v); return s === null ? (l === 'none' ? l : null) : /\b(?:var|env)\(/.test(l) ? anyValue(k, v) : shadowText(s, k === 'box-shadow' ? 4 : 3, k === 'box-shadow'); }
  if (k === 'cursor' && /^-?[a-z-]+$/.test(l) && !CURSORS.has(l)) return null;
  if (k in TRANSITION_NAME_WORDS) return transitionNameValue(k, v);
  if (k === 'animation-range-start' || k === 'animation-range-end') return cssRangeValue(k, v);
  if (CORNER_SHAPE.test(k)) return /\b(?:var|env)\(/i.test(v) ? anyValue(k, v) : cornerShapeValue(v);
  if (INTRINSIC.test(k)) { const l = cssParts(v); return l === null ? null : intrinsicValue(l); }
  if (g === null || g.any) return k === 'aspect-ratio' ? ratioText(anyValue(k, v)) : anyValue(k, v);
  const parts = cssParts(v);
  if (parts === null || parts.length === 0) return null;
  const out = [[]];
  for (const p of parts) {
    if (p === '/') return null;
    if (p === ',') { if (!g.list || out.at(-1).length === 0) return null; out.push([]); continue; }
    const x = takePart(g, p);
    if (x === null) return null;
    out.at(-1).push(x);
    if (out.at(-1).length > g.most) return null;
  }
  if (out.some((x) => x.length < g.least || WIDE.has(x[0]))) return null;
  if (g.most > 1) for (const x of out) if (x.length > 1 && ((x.includes('none') && !/^(?:scroll-snap-align|contain-intrinsic-|fill$|stroke$)/.test(k)) || x.includes('normal') || x.includes('auto') && !AUTO_IN_LIST.test(k))) return null;
  if (k === 'background-repeat' || k === 'mask-repeat') for (const x of out) { const i = ['repeat no-repeat', 'no-repeat repeat'].indexOf(x.join(' ')); if (i >= 0) x.splice(0, 2, i ? 'repeat-y' : 'repeat-x'); else if (x.length > 1 && /-[xy]/.test(x.join())) return null; }
  if (k === 'fill' || k === 'stroke') { const x = out[0]; if (x.length === 2 && (!x[0].startsWith('url(') || x[1].startsWith('url(') || x[1].startsWith('context-'))) return null; }
  if (k === 'contain' && out[0].length > 1) { const all = ['size', 'inline-size', 'block-size', 'layout', 'style', 'paint']; return new Set(out[0]).size < out[0].length || out[0].some((x) => !all.includes(x)) ? null : all.filter((x) => out[0].includes(x)).join(' '); }
  if (k === 'paint-order') {
    // (What comes last by itself is not said.)
    const x = out[0], all = ['fill', 'stroke', 'markers'];
    if (new Set(x).size < x.length) return null;
    if (x[0] !== 'normal') { const full = [...x, ...all.filter((w) => !x.includes(w))]; return full[1] === all.find((w) => w !== full[0]) ? full[0] : `${full[0]} ${full[1]}`; }
  }
  if (SHARE.test(k) && /^[^(]*%$/.test(out[0][0])) return cssNumber(`${+(parseFloat(out[0][0]) / 100).toPrecision(12)}`);
  if (MOVING.test(k)) { const l = movingParts(k, out.map((x) => x[0])); return l === null ? null : l.join(', '); }
  if (k.startsWith('counter-')) {
    const l = [], or = k === 'counter-increment' ? '1' : '0', word = (x) => !/^[-+\d.]/.test(x) && (!x.endsWith(')') || x.startsWith('reversed('));
    if (out[0][0] === 'none') return out[0].length === 1 ? 'none' : null;
    for (const x of out[0]) { if (word(x)) { if (l.length && word(l.at(-1)) && !l.at(-1).startsWith('reversed(')) l.push(or); l.push(x); } else { if (l.length === 0 || !word(l.at(-1))) return null; l.push(x); } }
    if (word(l.at(-1)) && !l.at(-1).startsWith('reversed(')) l.push(or);
    return l.join(' ');
  }
  if (k === 'clip' && out[0][0].startsWith('rect(')) { const l = out[0][0].slice(5, -1).split(/[,\s]+/); return l.length === 4 ? `rect(${l.map((x) => (x === '0' ? '0px' : x)).join(', ')})` : null; }
  if (k === 'd' && /^path\(\s*["']/i.test(out[0][0])) { const s = pathSteps(unquoted(out[0][0].slice(5, -1).trim())); return s.length === 0 ? null : `path("${pathText(s)}")`; }
  if (k === 'translate') for (const x of out) for (const i of [2, 1]) if (x.length === i + 1 && x[i] === '0px') x.pop();
  if (k === 'rotate' && out[0].length === 1 && /^[-\d.]+$/.test(out[0][0])) return null;
  if (k === 'stroke-dasharray') return out.flat().join(', ');
  // (`border-area` and `text` only go together, in this order: CSS Backgrounds 4.)
  if (k === 'background-clip') for (const x of out) if (x.length === 2) { if (!(x.includes('text') && x.includes('border-area'))) return null; x.splice(0, 2, 'border-area', 'text'); }
  // (`[ <number> | <percentage> ]{1,4} && fill?`: the numbers as few as say the same, then `fill`: CSS Backgrounds 3.)
  if (k === 'border-image-slice' || k === 'mask-border-slice') {
    const x = out[0], at = x.indexOf('fill');
    if (x.lastIndexOf('fill') !== at || (at > 0 && at < x.length - 1)) return null;
    const n = x.filter((t) => t !== 'fill');
    if (n.length < 1 || n.length > 4) return null;
    const v = [n[0], n[1] ?? n[0], n[2] ?? n[0], n[3] ?? n[1] ?? n[0]], c = v[3] !== v[1] ? 4 : v[2] !== v[0] ? 3 : v[1] !== v[0] ? 2 : 1;
    return `${v.slice(0, c).join(' ')}${at >= 0 ? ' fill' : ''}`;
  }
  // (One axis only, an edge then how far from it: CSS Backgrounds 4.)
  if (k === 'background-position-x' || k === 'background-position-y') { const edge = k.endsWith('x') ? /^(?:left|right|x-start|x-end)$/ : /^(?:top|bottom|y-start|y-end)$/; for (const x of out) if (x.length === 2 && (!edge.test(x[0]) || /^[a-z-]+$/i.test(x[1]))) return null; }
  // (`[ auto | reverse ] || <angle>`, the word first: CSS Motion.)
  if (k === 'offset-rotate' && out[0].length === 2) { const x = out[0], w = (t) => t === 'auto' || t === 'reverse'; if (w(x[0]) === w(x[1])) return null; if (!w(x[0])) x.reverse(); }
  if (k === 'background-size' || k === 'mask-size') for (const x of out) if (x.length === 1 && /^[-+.\dc]/.test(x[0]) && x[0] !== 'cover' && x[0] !== 'contain') x.push('auto');
  if (g.most === 2) for (const x of out) if (x[0] === x[1] && /radius$|^(?:background|mask)-(?:size|repeat)$|^(?:border-image|mask-border)-repeat$/.test(k) && (x[0] === 'auto' || !k.endsWith('-size'))) x.pop();
  return out.map((x) => x.join(' ')).join(', ');
}
/** `clip-path`, `shape-outside`, `offset-path` with a basic shape, `ray()` or a box (CSS Shapes 1 and 2, CSS Masking,
 * CSS Motion): checked by the grammar of the shape and written as the other browsers write it, the box after the shape
 * and left out when it is the usual one. undefined = not a value read here (an address, an image, `shape()`, `var()`). */
function shapedValue(k, v) {
  const p = cssParts(v);
  if (p === null || p.length === 0 || p.length > 2 || p.some((x) => /\b(?:var|env|attr)\(/i.test(x))) return undefined;
  const boxes = k === 'offset-path' ? ['content-box', 'padding-box', 'border-box', 'fill-box', 'stroke-box', 'view-box'] : k === 'clip-path' ? ['content-box', 'padding-box', 'border-box', 'margin-box', 'half-border-box', 'fill-box', 'stroke-box', 'view-box'] : ['content-box', 'padding-box', 'border-box', 'margin-box', 'half-border-box'];
  const usual = k === 'shape-outside' ? 'margin-box' : 'border-box';
  let shape = null, box = null;
  for (const x of p) {
    const [type, text] = cssPart(x);
    if (type === 'ident') { const w = lower(text); if (p.length === 1 && w === 'none') return undefined; if (box !== null || !boxes.includes(w)) return null; box = w; continue; }
    if (type !== 'fn' || shape !== null) return type === 'url' || type === 'image' ? undefined : null;
    shape = x;
  }
  if (shape === null) return box;
  const name = lower(shape.slice(0, shape.indexOf('(')));
  if (name === 'ray' && k !== 'offset-path') return null;
  const inner = cssParts(shape.slice(name.length + 1, -1));
  if (inner === null) return null;
  const t = basicShape(name, inner, k);
  if (t === undefined) return undefined;
  return t === null ? null : box === null || box === usual ? t : `${t} ${box}`;
}
/** CSS Borders 4, `border-shape`: `none | [ <basic-shape> <geometry-box>? ]{1,2}`, as it is written back; null = wrong.
 * `parts` = the shapes with their boxes, when they are wanted. */
const SHAPE_BOXES = ['content-box', 'padding-box', 'border-box', 'margin-box', 'half-border-box', 'fill-box', 'stroke-box', 'view-box'];
function borderShapeParts(v) {
  const p = cssParts(v);
  if (p === null || p.length === 0) return null;
  const l = [];
  for (const x of p) {
    const [type, text] = cssPart(x);
    if (type === 'fn') { l.push({ shape: x, box: null }); continue; }
    const w = type === 'ident' ? lower(text) : '';
    if (!SHAPE_BOXES.includes(w) || l.length === 0 || l.at(-1).box !== null) return null;
    l.at(-1).box = w;
  }
  if (l.length < 1 || l.length > 2) return null;
  // (One shape stands in the middle of the border; of two, the outer one is at the border box, the inner one at the padding box.)
  const usual = l.length === 1 ? ['half-border-box'] : ['border-box', 'padding-box'];
  l.forEach((g, i) => { g.box ??= usual[i]; });
  return l;
}
function borderShapeText(l) {
  const usual = l.length === 1 ? ['half-border-box'] : ['border-box', 'padding-box'];
  return l.map((g, i) => (g.box === usual[i] ? g.shape : `${g.shape} ${g.box}`)).join(' ');
}
function borderShapeValue(v) {
  if (lower(asciiTrim(v)) === 'none') return 'none';
  const l = borderShapeParts(v);
  if (l === null) return null;
  for (const g of l) { const t = shapedValue('clip-path', g.shape); if (typeof t !== 'string' || !t.includes('(')) return null; g.shape = t; }
  return borderShapeText(l);
}
/** One basic shape (its name and the parts inside it), as it is written back; null = wrong, undefined = not known here. */
function basicShape(name, l, k) {
  const lp = (x, positive) => { if (x === undefined) return null; const [type, text] = cssPart(x); if (x === '0') return '0px'; if (type === 'len' || type === 'pct') return positive && text[0] === '-' ? null : text; return type === 'math' && !/(?:deg|rad|turn|grad)\b/.test(text) ? text : null; };
  const word = (x) => (x !== undefined && cssPart(x)[0] === 'ident' ? lower(x) : null);
  const at = (rest) => { if (rest.length === 0 || rest.length === 3 || rest.length > 4) return null; const xy = readPosition(rest); return xy === null ? null : xy.join(' '); };
  const fewest = (a) => { const x = [...a]; if (x.length === 4 && x[3] === x[1]) x.pop(); if (x.length === 3 && x[2] === x[0]) x.pop(); if (x.length === 2 && x[1] === x[0]) x.pop(); return x; };
  // `round <'border-radius'>`: '' = nothing to say, null = wrong.
  const rounded = (r) => {
    if (r.length === 0) return null;
    const cut = r.indexOf('/'), a = cut < 0 ? r : r.slice(0, cut), b = cut < 0 ? a : r.slice(cut + 1);
    if (a.length < 1 || a.length > 4 || b.length < 1 || b.length > 4 || b.includes('/')) return null;
    const x = a.map((y) => lp(y, true)), y = b.map((z) => lp(z, true));
    if (x.includes(null) || y.includes(null)) return null;
    const full = (q) => [q[0], q[1] ?? q[0], q[2] ?? q[0], q[3] ?? q[1] ?? q[0]];
    const fx = full(x), fy = full(y);
    if ([...fx, ...fy].every((z) => /^0(?:px|%)?$/.test(z) || z === '0px')) return '';
    const sx = fewest(fx), sy = fewest(fy);
    return ` round ${sx.join(' ')}${fy.join() === fx.join() ? '' : ` / ${sy.join(' ')}`}`;
  };
  const split = (word_) => { const i = l.findIndex((x) => word(x) === word_); return i < 0 ? [l, null] : [l.slice(0, i), l.slice(i + 1)]; };
  if (l.includes(',') && !['polygon', 'path', 'shape'].includes(name)) return null;
  switch (name) {
    case 'inset': {
      const [a, r] = split('round'), x = a.map((y) => lp(y, false));
      if (x.length < 1 || x.length > 4 || x.includes(null)) return null;
      const round = r === null ? '' : rounded(r);
      return round === null ? null : `inset(${fewest([x[0], x[1] ?? x[0], x[2] ?? x[0], x[3] ?? x[1] ?? x[0]]).join(' ')}${round})`;
    }
    case 'xywh':
    case 'rect': {
      const [a, r] = split('round'), x = a.map((y, i) => (name === 'rect' && word(y) === 'auto' ? 'auto' : lp(y, name === 'xywh' && i > 1)));
      if (x.length !== 4 || x.includes(null)) return null;
      const round = r === null ? '' : rounded(r);
      return round === null ? null : `${name}(${x.join(' ')}${round})`;
    }
    case 'circle':
    case 'ellipse': {
      // (At `shape-outside` an ellipse has no radius or both, as its tests ask; `clip-path` still takes one, as its
      // tests ask. The corners are of CSS Shapes 2.)
      const [a, r] = split('at'), most = name === 'circle' ? 1 : 2;
      if (a.length > most || (name === 'ellipse' && a.length === 1 && k === 'shape-outside')) return null;
      const sizes = a.map((x) => (['closest-side', 'farthest-side', 'closest-corner', 'farthest-corner'].includes(word(x)) ? word(x) : lp(x, true)));
      if (sizes.includes(null)) return null;
      const place = r === null ? '' : at(r);
      if (place === null) return null;
      const said = sizes.every((x) => x === 'closest-side') ? [] : sizes;
      return `${name}(${[...said, ...(place === '' ? [] : [`at ${place}`])].join(' ')})`;
    }
    case 'shape': {
      // CSS Shapes 2: `shape( <fill-rule>? from <position> , <shape-command># )`.
      const g = layersOf(l);
      if (g === null || g.length < 2) return null;
      const head = g[0];
      let i = 0, rule = '';
      if (['nonzero', 'evenodd'].includes(word(head[0]))) { if (word(head[0]) === 'evenodd') rule = 'evenodd '; i = 1; }
      if (word(head[i]) !== 'from') return null;
      const start = at(head.slice(i + 1));
      if (start === null) return null;
      const pair = (q) => { if (q.length !== 2) return null; const x = q.map((y) => (word(y) === null ? lp(y, false) : null)); return x.includes(null) ? null : x.join(' '); };
      // (The end of a command: a position after `to`, two lengths after `by`.)
      const end = (q, by) => (q.length === 0 ? null : by ? pair(q) : at(q));
      // A control point: after `to` a position, or two lengths with where they are from (`origin` goes without saying);
      // after `by` two lengths (`start` goes without saying).
      const control = (q, by) => {
        const f = q.findIndex((x) => word(x) === 'from');
        if (f < 0) return by ? pair(q) : pair(q) ?? at(q);
        const w = word(q[f + 1]);
        if (f !== 2 || q.length !== 4 || !['start', 'end', 'origin'].includes(w)) return null;
        const c = pair(q.slice(0, 2));
        return c === null ? null : w === (by ? 'start' : 'origin') ? c : `${c} from ${w}`;
      };
      const out = [];
      for (const q of g.slice(1)) {
        const c = word(q[0]);
        if (c === 'close') { if (q.length !== 1) return null; out.push('close'); continue; }
        const how = word(q[1]), by = how === 'by', rest = q.slice(2);
        if (how !== 'to' && !by) return null;
        if (c === 'move' || c === 'line') { const e = end(rest, by); if (e === null) return null; out.push(`${c} ${how} ${e}`); continue; }
        if (c === 'hline' || c === 'vline') {
          if (rest.length !== 1) return null;
          const w = word(rest[0]), words = c === 'hline' ? ['left', 'center', 'right', 'x-start', 'x-end'] : ['top', 'center', 'bottom', 'y-start', 'y-end'];
          const x = w !== null ? (!by && words.includes(w) ? w : null) : lp(rest[0], false);
          if (x === null) return null;
          out.push(`${c} ${how} ${x}`);
          continue;
        }
        if (c === 'curve' || c === 'smooth') {
          const wi = rest.findIndex((x) => word(x) === 'with');
          if (c === 'curve' && wi < 0) return null;
          const e = end(wi < 0 ? rest : rest.slice(0, wi), by);
          if (e === null) return null;
          let text = `${c} ${how} ${e}`;
          if (wi >= 0) {
            const cs = rest.slice(wi + 1), cut = cs.indexOf('/'), parts = cut < 0 ? [cs] : [cs.slice(0, cut), cs.slice(cut + 1)];
            if (parts.length > (c === 'curve' ? 2 : 1) || parts.some((x) => x.length === 0 || x.includes('/'))) return null;
            const t = parts.map((x) => control(x, by));
            if (t.includes(null)) return null;
            text += ` with ${t.join(' / ')}`;
          }
          out.push(text);
          continue;
        }
        if (c === 'arc') {
          const oi = rest.findIndex((x) => word(x) === 'of');
          if (oi < 0) return null;
          const e = end(rest.slice(0, oi), by), tail = rest.slice(oi + 1), radii = [];
          if (e === null) return null;
          let j = 0;
          while (j < tail.length && radii.length < 2 && word(tail[j]) === null && lp(tail[j], false) !== null) radii.push(lp(tail[j++], false));
          if (radii.length === 0) return null;
          let sweep = null, size = null, turn = null;
          for (; j < tail.length; j++) {
            const w = word(tail[j]);
            if (w === 'cw' || w === 'ccw') { if (sweep !== null) return null; sweep = w; } else if (w === 'large' || w === 'small') { if (size !== null) return null; size = w; } else if (w === 'rotate' && turn === null) {
              const [type, text] = cssPart(tail[j + 1] ?? '');
              if (type !== 'angle' && !(type === 'math' && /(?:deg|rad|turn|grad)\b/.test(text))) return null;
              turn = text; j++;
            } else return null;
          }
          out.push(`arc ${how} ${e} of ${radii.join(' ')}${sweep === 'cw' ? ' cw' : ''}${size === 'large' ? ' large' : ''}${turn !== null && !/^[+-]?0(?:\.0*)?(?:deg|rad|grad|turn)$/.test(turn) ? ` rotate ${turn}` : ''}`);
          continue;
        }
        return null;
      }
      return `shape(${rule}from ${start}, ${out.join(', ')})`;
    }
    case 'polygon': {
      const g = layersOf(l);
      if (g === null) return null;
      let head = [];
      if (g[0].length > 0 && word(g[0][0]) !== null) {
        const h = g.shift();
        let i = 0;
        if (['nonzero', 'evenodd'].includes(word(h[0]))) { if (word(h[0]) === 'evenodd') head.push('evenodd'); i = 1; }
        if (word(h[i]) === 'round') { const [type, text] = cssPart(h[i + 1] ?? ''); if (!((type === 'len' && text[0] !== '-') || h[i + 1] === '0' || type === 'math')) return null; if (!/^0(?:px)?$/.test(h[i + 1])) head.push(`round ${text}`); i += 2; }
        if (i !== h.length || i === 0) return null;
      }
      if (g.length === 0) return null;
      const points = g.map((q) => (q.length === 2 ? [lp(q[0], false), lp(q[1], false)] : [null]));
      if (points.some((q) => q.includes(null))) return null;
      return `polygon(${[...(head.length ? [head.join(' ')] : []), ...points.map((q) => q.join(' '))].join(', ')})`;
    }
    case 'path': {
      const g = layersOf(l);
      if (g === null || g.length > 2 || g.some((q) => q.length !== 1)) return null;
      let rule = '';
      if (g.length === 2) { const w = word(g[0][0]); if (k === 'offset-path' || !['nonzero', 'evenodd'].includes(w)) return null; if (w === 'evenodd') rule = 'evenodd, '; }
      const [type, text] = cssPart(g.at(-1)[0]);
      if (type !== 'string') return null;
      const steps = pathSteps(unquoted(text));
      if (steps.length === 0 || !steps.whole) return null;
      return `path(${rule}"${pathText(steps)}")`;
    }
    case 'ray': {
      let angle = null, size = null, contain = false, place = null;
      for (let i = 0; i < l.length; i++) {
        const [type, text] = cssPart(l[i]), w = word(l[i]);
        if (type === 'angle' || (type === 'math' && /(?:deg|rad|turn|grad)\b/.test(text))) { if (angle !== null) return null; angle = text; continue; }
        if (['closest-side', 'closest-corner', 'farthest-side', 'farthest-corner', 'sides'].includes(w)) { if (size !== null) return null; size = w; continue; }
        if (w === 'contain') { if (contain) return null; contain = true; continue; }
        if (w === 'at' && place === null) { let j = i + 1; while (j < l.length && j - i <= 4 && isPlace(l[j])) j++; place = at(l.slice(i + 1, j)); if (place === null) return null; i = j - 1; continue; }
        return null;
      }
      if (angle === null) return null;
      return `ray(${[angle, ...(size !== null && size !== 'closest-side' ? [size] : []), ...(contain ? ['contain'] : []), ...(place !== null ? [`at ${place}`] : [])].join(' ')})`;
    }
  }
  return undefined;
}
/** `animation-range-start` / `-end` (CSS Animations 2): `[ normal | <length-percentage> | <timeline-range-name> <length-percentage>? ]#`. */
const CSS_RANGE_NAMES = new Set(['cover', 'contain', 'entry', 'exit', 'entry-crossing', 'exit-crossing']);
/** One range from `l` at `i`: { name, at, n = how many parts }; null = none there. */
function cssRangeAt(l, i) {
  const p = l[i];
  if (p === undefined || p === ',') return null;
  const w = lower(p), at = (t) => { if (t === undefined || t === ',' || /^(?:auto|inherit|initial|unset|revert|revert-layer|revert-rule)$/i.test(t)) return null; const x = longhandValue('margin-top', t); return x === null || x === 'auto' ? null : x; };
  if (w === 'normal') return { name: null, at: 'normal', n: 1 };
  if (CSS_RANGE_NAMES.has(w)) { const x = at(l[i + 1]); return { name: w, at: x, n: x === null ? 1 : 2 }; }
  const x = at(p);
  return x === null ? null : { name: null, at: x, n: 1 };
}
/** As it is written back: the offset that goes without saying (0% at the start, 100% at the end) is left out. */
const cssRangeText = (r, end) => (r.name === null ? r.at : r.at === null || r.at === (end ? '100%' : '0%') ? r.name : `${r.name} ${r.at}`);
function cssRangeValue(k, v) {
  const l = cssParts(v), out = [];
  if (l === null || l.length === 0) return null;
  for (let i = 0; i < l.length; i++) {
    const r = cssRangeAt(l, i);
    if (r === null) return null;
    out.push(cssRangeText(r, k.endsWith('-end')));
    i += r.n;
    if (i < l.length && l[i] !== ',') return null;
    if (i === l.length - 1) return null;
  }
  return out.join(', ');
}
/** "16" is the ratio 16 / 1. */
/** (`auto || <ratio>`) */
const RATIO = /^(?:(auto)(?:\s+(?=[\d.+])|$))?(?:\+?(\d*\.?\d+)(?:\s*\/\s*\+?(\d*\.?\d+))?(?:\s+(auto))?)?$/i;
const ratioText = (t) => {
  if (t === null || t.includes('(') || WIDE.has(lower(t))) return t;
  const m = RATIO.exec(t.trim());
  if (m === null || t.trim() === '' || (m[1] !== undefined && m[4] !== undefined)) return null;
  const r = m[2] === undefined ? '' : `${+m[2]} / ${+(m[3] ?? 1)}`;
  return m[1] !== undefined || m[4] !== undefined ? `auto${r && ` ${r}`}` : r;
};
const CURSORS = new Set('auto default none context-menu help pointer progress wait cell crosshair text vertical-text alias copy move no-drop not-allowed grab grabbing e-resize n-resize ne-resize nw-resize s-resize se-resize sw-resize w-resize ew-resize ns-resize nesw-resize nwse-resize col-resize row-resize all-scroll zoom-in zoom-out hand -webkit-grab -webkit-grabbing -webkit-zoom-in -webkit-zoom-out'.split(' '));
/** The names of view transitions (CSS View Transitions 1 and 2): their own keywords, else custom identifiers (one, or for
 *  `view-transition-class` several), never `default` nor one of their keywords; null = wrong. */
const TRANSITION_NAME_WORDS = { 'view-transition-name': ['none', 'auto', 'match-element'], 'view-transition-class': ['none'], 'view-transition-group': ['normal', 'contain', 'nearest', 'none'], 'view-transition-scope': ['none', 'auto'] };
function transitionNameValue(k, v) {
  const p = cssParts(v), words = TRANSITION_NAME_WORDS[k];
  if (p === null || p.length === 0) return /\b(?:var|env)\(/i.test(v) ? anyValue(k, v) : null;
  if (p.some((x) => /^(?:var|env)\(/i.test(x))) return anyValue(k, v);
  const out = [];
  for (const x of p) {
    const [type, text] = cssPart(x), l = lower(text);
    if (type !== 'ident' || l === 'default' || WIDE.has(l)) return null;
    if (words.includes(l)) { if (p.length > 1) return null; return l; }
    if (k === 'view-transition-scope') return null;
    out.push(text);
  }
  if (out.length > 1 && k !== 'view-transition-class') return null;
  return out.join(' ');
}
/** One position: always two values, the horizontal one first. */
const POSITIONED = new Set(['object-position', 'offset-anchor', 'offset-position', 'perspective-origin', 'transform-origin', 'mask-position']);
function placeValue(k, l, v) {
  if ((l === 'auto' && k.startsWith('offset-')) || (l === 'normal' && k === 'offset-position')) return l;
  const p = cssParts(v);
  if (k === 'mask-position') { const x = p === null ? null : layersOf(p)?.map((q) => (q.length === 3 ? null : readPosition(q))); return !x || x.includes(null) ? null : x.map((q) => q.join(' ')).join(', '); }
  if (k === 'transform-origin' && p !== null && p.length === 3) { const x = readPosition(p.slice(0, 2)), z = takePart({ words: new Set(['len']) }, p[2]); return x === null || z === null ? null : `${x.join(' ')} ${z}`; }
  if (k === 'transform-origin' && p !== null && p.length > 3) return null;
  const x = p === null || p.length === 3 ? null : readPosition(p);
  return x === null ? null : x.join(' ');
}
const SHARE = /opacity$|^shape-image-threshold$/;
const AUTO_IN_LIST = /^(?:background-size|mask-size|border-image-width|mask-border-width|contain-intrinsic-|grid-auto-|offset-rotate|hyphenate-limit-chars|text-decoration-inset)/;
const MOVING = /^(?:transition-property|animation-name|(?:transition|animation)-timing-function)$/;
/** The lists of transitions and animations: what their grammar does not say; null = wrong. */
function movingParts(k, l) {
  if (k === 'transition-property') return l.some((x) => lower(x) === 'default' || WIDE.has(lower(x)) || (x === 'none' && l.length > 1)) ? null : l;
  if (k === 'animation-name') {
    const out = l.map((x) => (x[0] !== '"' ? (lower(x) === 'default' || WIDE.has(lower(x)) ? null : x) : ((n) => (n === '' ? null : /^(?:none|default|initial|inherit|unset|revert|revert-layer|revert-rule)$/i.test(n) ? x : win.CSS.escape(n)))(unquoted(x).replace(/\\([0-9a-f]{1,6})\s?/gi, (_, h) => String.fromCodePoint(Math.min(0x10ffff, parseInt(h, 16)))))));
    return out.includes(null) ? null : out;
  }
  const out = l.map((x) => {
    if (/^linear\(/i.test(x)) return linearSaid(x);
    if (/calc|var\(|sign|min\(|max\(|clamp|sibling-(?:index|count)\(/i.test(x)) return /^steps\(/i.test(x) && !/var\(|sibling-/i.test(x) && /NaN/.test(mathInside(x, false) ?? '') ? null : x;
    try { return parseEasing(x).text; } catch { return null; }
  });
  return out.includes(null) ? null : out;
}
/** `linear(…)` as it is said (CSS Easing 2): each stop as written, its number first, sums of percentages made short; null = wrong. */
function linearSaid(x) {
  const m = /^linear\((.*)\)$/is.exec(asciiTrim(x)), stops = m === null ? null : layersOf(cssParts(m[1]) ?? []);
  if (stops === null || stops.length < 2) return null;
  const said = [], worked = [];
  for (const g of stops) {
    const n = g.findIndex((t) => NUMBER_TEXT.test(t) || (MATH.test(t) && /^-?[\d.e+-]+$/i.test(mathInside(t, true) ?? ''))), at = g.filter((_, i) => i !== n);
    if (n < 0 || at.length > 2 || (n !== 0 && n !== g.length - 1)) return null;
    const pct = at.map((t) => { const w = MATH.test(t) ? mathInside(t, true) : t; return w !== null && /^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?%$/i.test(w) ? [MATH.test(t) ? mathInside(t, false) ?? t : `${+w.slice(0, -1)}%`, w] : null; });
    if (pct.includes(null)) return null;
    const num = NUMBER_TEXT.test(g[n]) ? `${+g[n]}` : mathInside(g[n], false) ?? g[n], v = NUMBER_TEXT.test(g[n]) ? num : mathInside(g[n], true);
    said.push([num, ...pct.map((p) => p[0])].join(' '));
    worked.push([v, ...pct.map((p) => p[1])].join(' '));
  }
  let e;
  try { e = parseEasing(`linear(${worked.join(', ')})`); } catch { return null; }
  // (A sum that is not a number, `calc(0/0)`, is 0, and the stops are said placed.)
  return /NaN/.test(said.join()) ? e.text : `linear(${said.join(', ')})`;
}
const NUMBER_TEXT = /^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i;
/** A list of easings as computed: `linear(…)` with every stop placed, sums worked out, the x of `cubic-bezier()` kept between 0 and 1. */
function easingsWorked(t) {
  if (!/(?:linear|cubic-bezier)\(/i.test(t)) return t;
  return listOf(t).map((x) => {
    const w = MATH.test(x) || HAS_MATH.test(x) ? mathInside(x, true) ?? x : x;
    try {
      if (/^linear\(/i.test(w)) return parseEasing(w).text;
      const c = /^cubic-bezier\((.*)\)$/i.exec(w), n = c === null ? null : c[1].split(',').map((y) => +asciiTrim(y));
      if (n !== null && n.length === 4 && n.every((y) => y - y === 0)) { n[0] = Math.min(1, Math.max(0, n[0])); n[2] = Math.min(1, Math.max(0, n[2])); return parseEasing(`cubic-bezier(${n.join(', ')})`).text; }
    } catch { /* as it is */ }
    return x;
  }).join(', ');
}
/** A sum of numbers or times (`calc(2 * 3s)`) → [number, "" or "s"]; null = we cannot tell. */
function mathOf(t) {
  let i = 0;
  const space = () => { while (/\s/.test(t[i] ?? '')) i++; };
  const one = () => {
    space();
    const f = /^(?:calc)?\(/i.exec(t.slice(i));
    if (f) { i += f[0].length; const v = sum(); space(); if (t[i++] !== ')') return null; return v; }
    const m = /^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(m?s)?(?![\w%])/i.exec(t.slice(i));
    if (!m) return null;
    i += m[0].length;
    return m[2] === undefined ? [+m[1], ''] : [lower(m[2]) === 'ms' ? +m[1] / 1000 : +m[1], 's'];
  };
  const product = () => { let v = one(); for (;;) { space(); const o = t[i]; if (v === null || (o !== '*' && o !== '/')) return v; i++; const w = one(); if (w === null || (o === '/' ? w[1] !== '' : v[1] !== '' && w[1] !== '')) return null; v = o === '*' ? [v[0] * w[0], v[1] || w[1]] : [v[0] / w[0], v[1]]; } };
  const sum = () => { let v = product(); for (;;) { space(); const o = t[i]; if (v === null || (o !== '+' && o !== '-')) return v; i++; const w = product(); if (w === null || w[1] !== v[1]) return null; v = [o === '+' ? v[0] + w[0] : v[0] - w[0], v[1]]; } };
  const v = one();
  space();
  return v === null || i < t.length || v[0] - v[0] !== 0 ? null : v;
}
/** The computed value of a longhand of transitions and animations, from what the page engine says. */
function computedMotion(k, v) {
  if (v === null || v === '' || WIDE.has(lower(v))) return INITIAL.get(k) ?? (k === 'animation-composition' ? 'replace' : /^animation-range/.test(k) ? 'normal' : '');
  const t = cssTaken(k, v);
  // (A shorthand that the page engine gives whole, `animation-range`: written back as its parts say.)
  if (Array.isArray(t) && SHORTHANDS.has(k)) return t.some((x) => x.length > 2 || x[1] === '') ? v : SHORTHANDS.get(k).write(t.map((x) => x[1]));
  if (typeof t !== 'string') return INITIAL.get(k) ?? v;
  return /-(?:duration|delay|iteration-count)$/.test(k) ? listOf(t).map((x) => { const n = /^[a-z]+$/i.test(x) ? null : mathOf(x); return n === null ? x : `${cssNumber(`${n[0]}`)}${n[1]}`; }).join(', ') : t;
}
/** A value only looked at as a whole. */
function anyValue(k, v) {
  const parts = cssParts(v);
  if (parts === null || parts.length === 0) return null;
  // Names written by the author keep their letters; so do the functions we do not know.
  const keep = /name|family|^(?:content|quotes|will-change|page|container|grid|counter|list-style-type|offset-path|clip-path|d|src|.*-(?:areas|scope|anchor|timeline).*|view-.*|.*settings|syntax|initial-value)$/.test(k) || k.startsWith('grid');
  let out = '';
  for (const p of parts) {
    if (p === ',') { out += ','; continue; }
    if (!keep && /^-(?:moz|ms|o)-[a-z-]+$/i.test(p)) return null;
    let [type, text] = p === '/' ? ['', '/'] : cssPart(p);
    if (type === 'wrong') return null;
    if ((type === 'fn' || type === 'image') && HAS_MATH.test(text)) { text = mathInside(text); if (text === null) return null; }
    out += (out === '' ? '' : ' ') + (type === 'ident' && !keep ? lower(text) : type === 'colorfn' || p[0] === '#' ? cssColor(p) ?? text : type === 'num' && text === '0' && ZERO_IS_LENGTH.has(k) ? '0px' : text);
  }
  return out;
}
// ---- the descriptors of `@font-face` (CSS Fonts 4, 4.1–4.11)

const FACE_DESCRIPTORS = new Set('src font-weight font-style font-stretch size-adjust ascent-override descent-override line-gap-override font-display'.split(' '));
const FONT_FORMATS = new Set('collection embedded-opentype opentype svg truetype woff woff2'.split(' '));
const FONT_TECHS = new Set('features-opentype features-aat features-graphite color-colrv0 color-colrv1 color-svg color-sbix color-cbdt variations variations-avarv2 palettes incremental'.split(' '));
const URL_MODIFIER = /^(?:cross-origin\(\s*(?:anonymous|use-credentials)\s*\)|integrity\(\s*(?:"[^"]*"|'[^']*')\s*\)|referrer-policy\(\s*[\w-]+\s*\))$/i;
const GOOD_URL = /^url\(\s*(?:"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'|(?:[^\s"'()\\]|\\[^\n])*)\s*\)$/is;
/** The text of a string or a name without its escapes (CSS Syntax 3, 4.3.7). */
const cssUnescape = (t) => t.replace(/\\([0-9a-f]{1,6})[ \t\n]?|\\(\n)|\\(.)/gis, (_, h, n, c) => (h ? String.fromCodePoint(parseInt(h, 16) === 0 || parseInt(h, 16) > 0x10ffff || (parseInt(h, 16) >= 0xd800 && parseInt(h, 16) <= 0xdfff) ? 0xfffd : parseInt(h, 16)) : n ? '' : c));
/** One source of `src`: `url() [format()]? [tech()]?` or `local(<family-name>)`; null = it is dropped. */
function faceSource(l) {
  if (l.length === 0) return null;
  const first = l[0];
  if (/^local\(/i.test(first)) {
    if (l.length !== 1 || !first.endsWith(')')) return null;
    const inner = cssParts(first.slice(first.indexOf('(') + 1, -1)) ?? [];
    if (inner.length === 0 || inner.includes(',')) return null;
    const t = inner.map(cssPart);
    if (t.length === 1 && t[0][0] === 'string') return `local(${t[0][1]})`;
    if (!t.every((x) => x[0] === 'ident') || (t.length === 1 && (WIDE.has(lower(t[0][1])) || lower(t[0][1]) === 'default'))) return null;
    // (Written back as a string: CSSOM 1, "serialize a local()".)
    return `local(${cssString(t.map((x) => cssUnescape(x[1])).join(' '))})`;
  }
  // (After a string, the modifiers of the request: CSS Values 5, 4.5.4.)
  const m = /^url\(\s*("(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*')\s+(.*?)\s*\)$/is.exec(first);
  let mods = '';
  if (m !== null) {
    const l = cssParts(m[2]) ?? [];
    const kinds = l.map((x) => lower(x.slice(0, x.indexOf('('))));
    if (l.length === 0 || !l.every((x) => URL_MODIFIER.test(x)) || new Set(kinds).size !== kinds.length) return null;
    mods = ` ${l.map((x) => tidyCss(x)).join(' ')}`;
  } else if (!/^url\(/i.test(first) || !GOOD_URL.test(first)) return null;
  const u = m !== null ? [null, m[1].slice(1, -1)] : /^url\(\s*(?:"((?:[^"\\]|\\.)*)"|'((?:[^'\\]|\\.)*)'|(.*?))\s*\)$/is.exec(first);
  let out = `url(${cssString(cssUnescape(u[1] ?? u[2] ?? u[3]))}${mods})`, i = 1;
  const fn = (name) => (i < l.length && new RegExp(`^${name}\\(`, 'i').test(l[i]) && l[i].endsWith(')') ? (cssParts(l[i++].slice(name.length + 1, -1)) ?? []) : undefined);
  const f = fn('format');
  if (f !== undefined) {
    if (f.length !== 1) return null;
    const [k, x] = cssPart(f[0]);
    if (k === 'string') { if (unquoted(x) === '') return null; out += ` format(${x})`; } else if (k === 'ident' && FONT_FORMATS.has(lower(x))) out += ` format(${lower(x)})`; else return null;
  }
  const t = fn('tech');
  if (t !== undefined) {
    const words = [];
    for (let j = 0; j < t.length; j++) {
      if (j % 2 === 1) { if (t[j] !== ',') return null; continue; }
      if (cssPart(t[j])[0] !== 'ident' || !FONT_TECHS.has(lower(t[j]))) return null;
      words.push(lower(t[j]));
    }
    if (words.length === 0 || t.length % 2 === 0) return null;
    out += ` tech(${words.join(', ')})`;
  }
  return i === l.length ? out : null;
}
/** A number of `font-weight` in `@font-face`: `normal`, `bold` or 1–1000 (`calc()` as it is). */
function faceWeight(p) {
  const x = longhandValue('font-weight', p), [k] = cssPart(p);
  if (x === null || WIDE.has(x) || x === 'lighter' || x === 'bolder' || (k === 'num' && !(parseFloat(p) >= 1 && parseFloat(p) <= 1000))) return null;
  return x;
}
/** The value of a descriptor of `@font-face` as it is written back, or null when it is wrong. */
function faceValue(k, v) {
  const parts = cssParts(v);
  if (parts === null || parts.length === 0) return null;
  const one = parts.length === 1 ? lower(parts[0]) : null;
  if (WIDE.has(one)) return null;
  const range = (f) => { if (one === 'auto') return 'auto'; if (parts.length > 2 || parts.includes(',')) return null; const l = parts.map(f); return l.some((x) => x === null) ? null : l[1] === undefined || l[0] === l[1] ? l[0] : `${l[0]} ${l[1]}`; };
  const percent = (p) => { const [t, x] = cssPart(p); return (t === 'pct' && !x.startsWith('-')) || (t === 'math' && /%/.test(x) && longhandValue('font-stretch', p) !== null) ? x : null; };
  switch (k) {
    case 'src': {
      const out = [];
      let cur = [];
      for (const p of [...parts, ',']) { if (p === ',') { const x = faceSource(cur); if (x !== null) out.push(x); cur = []; } else cur.push(p); }
      return out.length ? out.join(', ') : null;
    }
    case 'font-weight': return range(faceWeight);
    case 'font-stretch': return range((p) => { const x = longhandValue('font-stretch', p); return x === null || WIDE.has(x) || (cssPart(p)[0] === 'pct' && p.startsWith('-')) ? null : x; });
    case 'font-style': {
      if (one === 'auto' || one === 'normal' || one === 'italic') return one;
      if (lower(parts[0]) !== 'oblique' || parts.length > 3 || parts.includes(',')) return null;
      if (parts.length === 1) return 'oblique';
      const a = parts.slice(1).map((p) => { const x = longhandValue('font-style', `oblique ${p}`); return x === null ? null : x === 'normal' ? '0deg' : x.replace(/^oblique\s+/i, ''); });
      if (a.some((x) => x === null)) return null;
      const zero = (x) => /^0(?:deg|rad|grad|turn)$/.test(x);
      if (a.length === 1 || a[0] === a[1]) return zero(a[0]) ? 'normal' : `oblique ${a[0]}`;
      return `oblique ${a[0]} ${a[1]}`;
    }
    case 'size-adjust': return parts.length === 1 ? percent(parts[0]) : null;
    case 'ascent-override': case 'descent-override': case 'line-gap-override':
      return parts.length === 1 ? (one === 'normal' ? 'normal' : percent(parts[0])) : null;
    case 'font-display': return /^(?:auto|block|swap|fallback|optional)$/.test(one ?? '') ? one : null;
  }
  return anyValue(k, v);
}
// ---- the descriptors of `@font-palette-values` (CSS Fonts 4, 9.2)

const PALETTE_DESCRIPTORS = new Set(['font-family', 'base-palette', 'override-colors']);
/** A colour that needs nothing of an element: not `currentcolor`, a system colour or `light-dark()` (CSS Color 5, `<absolute-color-base>`). */
const absoluteColor = (t) => { const c = cssColor(t); return c === null || /\b(?:currentcolor|light-dark)\b/i.test(t) || (t.match(/-?[a-z][\w-]*/gi) ?? []).some((w) => SYSTEM_COLORS.has(lower(w))) ? null : c; };
/** The value of a descriptor of `@font-palette-values` as it is written back, or null when it is wrong (or not one of them). */
function paletteValue(k, v) {
  const parts = cssParts(v);
  if (!PALETTE_DESCRIPTORS.has(k) || parts === null || parts.length === 0) return null;
  const whole = (t) => { const [x, n] = cssPart(t); return x === 'num' && /^\+?\d+$/.test(t) ? n : null; };
  switch (k) {
    case 'font-family': {
      const l = layersOf(parts);
      if (l === null || l.some((n) => n.length === 1 && cssPart(n[0])[0] === 'ident' && GENERIC.has(lower(n[0])) || n.some((x) => cssPart(x)[0] === 'fn'))) return null;
      return fontFamily(parts);
    }
    case 'base-palette': {
      if (parts.length !== 1) return null;
      const w = lower(parts[0]);
      return w === 'light' || w === 'dark' ? w : whole(parts[0]);
    }
    case 'override-colors': {
      const l = layersOf(parts);
      if (l === null) return null;
      const out = [];
      for (const x of l) {
        if (x.length !== 2) return null;
        const n = whole(x[0]), c = absoluteColor(x[1]);
        if (n === null || c === null) return null;
        out.push(`${n} ${c}`);
      }
      return out.join(', ');
    }
  }
  return null;
}
const ZERO_IS_LENGTH = new Set('border-spacing outline-offset text-underline-offset perspective-origin transform-origin object-position mask-position grid-template-columns grid-template-rows'.split(' '));

// ---- shorthands

/** name → { parts: its longhands, read(value parts, text) → values in the same order or null, write(values) → text or '' } */
const SHORTHANDS = CSS_.shorthands;
/** longhand → the shorthands it is a part of, the one with the most parts first. */
const IN_SHORT = CSS_.inShort;
const INITIAL = CSS_.initial;
function short(name, parts, read, write) { SHORTHANDS.set(name, { parts, read, write, wide: true }); }
/** One to four values for four sides. */
function four(name, parts) {
  short(name, parts, (l) => {
    if (l.length < 1 || l.length > 4) return null;
    const v = l.map((p, i) => longhandValue(parts[i], p));
    return v.some((x) => x === null || WIDE.has(x)) ? null : [v[0], v[1] ?? v[0], v[2] ?? v[0], v[3] ?? v[1] ?? v[0]];
  }, (v) => { const n = v[3] !== v[1] ? 4 : v[2] !== v[0] ? 3 : v[1] !== v[0] ? 2 : 1; return v.slice(0, n).join(' '); });
}
function two(name, a, b) {
  short(name, [a, b], (l) => { if (l.length < 1 || l.length > 2) return null; const x = longhandValue(a, l[0]), y = longhandValue(b, l[1] ?? l[0]); return x === null || y === null || WIDE.has(x) || (l.length > 1 && WIDE.has(y)) ? null : [x, y]; }, ([x, y]) => (x === y ? x : `${x} ${y}`));
}
/** Values in any order, each at most once; what is missing takes its first value. */
function readMixed(parts, l, many = 1) {
  const got = parts.map(() => null);
  let at = -1;
  for (const p of l) {
    let i = parts.findIndex((k, j) => got[j] === null && longhandValue(k, p) !== null);
    if (i < 0 && many > 1 && at >= 0) { const x = longhandValue(parts[at], `${got[at]} ${p}`); if (x !== null) { got[at] = x; continue; } }
    if (i < 0 || WIDE.has(lower(p))) return null;
    got[i] = longhandValue(parts[i], p);
    at = i;
  }
  return parts.map((k, i) => got[i] ?? INITIAL.get(k));
}
function anyOrder(name, parts, many = 1, first = 0) {
  short(name, parts, (l) => (l.length ? readMixed(parts, l, many) : null), (v) => { const l = v.filter((x, i) => x !== INITIAL.get(parts[i])); return l.length ? l.join(' ') : v[first]; });
}
const isX = (p) => /^(?:left|right|x-start|x-end)$/i.test(p), isY = (p) => /^(?:top|bottom|y-start|y-end)$/i.test(p), isMiddle = (p) => /^center$/i.test(p);
const isPlace = (p) => isX(p) || isY(p) || isMiddle(p) || ['len', 'pct', 'math'].includes(cssPart(p)[0]) || cssPart(p)[1] === '0';
/** One to four parts of a position → [x, y], or null. */
/** A position written so that it reads back the same: an offset from an edge on one axis wants one on the other too. */
function placePair(x, y) {
  const edged = (t) => /^(?:left|right|top|bottom|x-start|x-end|y-start|y-end)\s/i.test(t), bare = (t) => !edged(t) && /^[-+.\d]|^calc\(/i.test(t);
  if (edged(x) && bare(y)) return `${x} top ${y}`;
  if (edged(y) && bare(x)) return `left ${x} ${y}`;
  return `${x} ${y}`;
}
function readPosition(l) {
  const t = (p) => { const [k, x] = cssPart(p); return k === 'ident' ? lower(x) : x === '0' ? '0px' : x; }, far = (p) => !isX(p) && !isY(p) && !isMiddle(p);
  if (l.length < 1 || !l.every(isPlace)) return null;
  if (l.length === 1) return isY(l[0]) ? ['center', t(l[0])] : [t(l[0]), 'center'];
  if (l.length === 2) { const [a, b] = l; if (isY(b) || (!isX(b) && !isY(a))) return isY(a) ? null : [t(a), t(b)]; return (isX(b) && (isY(a) || isMiddle(a))) || (isY(a) && isMiddle(b)) ? [t(b), t(a)] : null; }
  if (l.length === 3) {
    // (Only `background-position` takes three.)
    const two_ = far(l[1]), a = two_ ? `${t(l[0])} ${t(l[1])}` : t(l[0]), b = two_ ? t(l[2]) : `${t(l[1])} ${t(l[2])}`, p = l[0], q = two_ ? l[2] : l[1];
    if (far(p) || far(q) || (two_ ? isMiddle(p) : isMiddle(q) || !far(l[2]))) return null;
    return isY(p) || isX(q) ? (isX(p) || isY(q) ? null : [b, a]) : isX(p) || isY(q) ? [a, b] : null;
  }
  if (l.length !== 4 || !far(l[1]) || !far(l[3])) return null;
  const a = `${t(l[0])} ${t(l[1])}`, b = `${t(l[2])} ${t(l[3])}`;
  return isX(l[0]) && isY(l[2]) ? [a, b] : isY(l[0]) && isX(l[2]) ? [b, a] : null;
}
const layersOf = (l) => { const out = [[]]; for (const p of l) if (p === ',') out.push([]); else out.at(-1).push(p); return out.some((x) => x.length === 0) ? null : out; };
const listOf = (v) => { const out = layersOf(cssParts(v) ?? []); return out === null ? [''] : out.map((x) => x.join(' ')); };
const GENERIC = new Set('serif sans-serif cursive fantasy monospace system-ui ui-serif ui-sans-serif ui-monospace ui-rounded math emoji fangsong'.split(' '));
/** The names of fonts: those without quotes become one text each. */
function fontFamily(l) {
  const names = layersOf(l);
  if (names === null || names.length === 0) return null;
  const out = [];
  for (const n of names) {
    const t = n.map(cssPart);
    if (t.length === 1 && t[0][0] === 'string') out.push(familyText(unquoted(t[0][1]))); else if (t.length === 1 && t[0][0] === 'fn' && /^(?:generic|var|env|attr|if)\(/i.test(t[0][1])) out.push(t[0][1]); else if (t.every((x) => x[0] === 'ident')) { if (t.length === 1 && (WIDE.has(lower(t[0][1])) || lower(t[0][1]) === 'default')) return null; const w = t.map((x) => x[1]).join(' '); out.push(GENERIC.has(lower(w)) ? lower(w) : w); } else return null;
  }
  return out.join(', ');
}
/** A name in quotes keeps them only when it would mean something else without. */
const familyText = (t) => (/^-?[a-z_\u0080-\uffff][\w\u0080-\uffff-]*(?: -?[a-z_\u0080-\uffff][\w\u0080-\uffff-]*)*$/i.test(t) && !GENERIC.has(lower(t)) && !WIDE.has(lower(t)) && !/^(?:default|-webkit-body|-webkit-standard|blinkmacsystemfont|-apple-system)$/i.test(t) ? t : cssString(t));

function layered(name, parts, order, none) {
  short(name, parts, (l) => {
    const layers = layersOf(l);
    if (layers === null) return null;
    const cols = parts.map(() => []);
    for (const g of layers) {
      const got = parts.map(() => null);
      for (const p of g) {
        const i = order.find((j) => got[j] === null && longhandValue(parts[j], p) !== null && !(parts[j] === 'transition-duration' && /^auto$/i.test(p)));
        if (i === undefined || WIDE.has(lower(p))) return null;
        got[i] = longhandValue(parts[i], p);
      }
      if (none !== undefined && layers.length > 1 && got[none] === 'none') return null;
      parts.forEach((k, j) => cols[j].push(got[j] ?? INITIAL.get(k)));
    }
    return cols.map((c) => c.join(', '));
  }, (v) => {
    const cols = v.map(listOf), n = cols[0].length;
    if (cols.some((c) => c.length !== n)) return '';
    return cols[0].map((_, i) => {
      const x = cols.map((c) => c[i]), dur = parts.findIndex((k) => k.endsWith('-duration')), del = parts.findIndex((k) => k.endsWith('-delay'));
      // (A name that another part could take as its word, `reverse`, `ease`, comes back only after that part is said: else it would be read as it.)
      const last = order[order.length - 1], word = /^-?[a-z][\w-]*$/i.test(x[last]) && lower(x[last]) !== 'none' ? x[last] : null, said = new Set();
      if (word !== null) parts.forEach((k, j) => { if (j !== last && longhandValue(k, word) !== null) said.add(j); });
      return x.filter((t, j) => said.has(j) || (t !== INITIAL.get(parts[j]) && !(j === dur && t === '0s')) || (j === dur && x[del] !== '0s')).join(' ') || (none === undefined ? 'none' : INITIAL.get(parts[none]));
    }).join(', ');
  });
}
function defineShorthands() {
  for (const x of ('background-image:none background-position-x:0% background-position-y:0% background-size:auto background-repeat:repeat background-attachment:scroll background-origin:padding-box background-clip:border-box background-color:transparent ' +
    'border-image-source:none border-image-slice:100% border-image-width:1 border-image-outset:0 border-image-repeat:stretch mask-border-source:none mask-border-slice:0 mask-border-width:auto mask-border-outset:0 mask-border-repeat:stretch mask-border-mode:alpha outline-width:medium outline-style:none outline-color:auto list-style-position:outside list-style-image:none list-style-type:disc ' +
    'column-rule-width:medium column-rule-style:none column-rule-color:currentcolor row-rule-width:medium row-rule-style:none row-rule-color:currentcolor column-rule-inset-cap-start:0px column-rule-inset-cap-end:0px row-rule-inset-cap-start:0px row-rule-inset-cap-end:0px column-rule-inset-junction-start:0% column-rule-inset-junction-end:0% row-rule-inset-junction-start:0% row-rule-inset-junction-end:0% flex-direction:row flex-wrap:nowrap text-decoration-line:none text-decoration-thickness:auto text-decoration-style:solid text-decoration-color:currentcolor ' +
    'text-emphasis-style:none text-emphasis-color:currentcolor column-width:auto column-count:auto font-style:normal font-variant-ligatures:normal font-variant-caps:normal font-variant-alternates:normal font-variant-numeric:normal ' +
    'font-variant-east-asian:normal font-variant-position:normal font-variant-emoji:normal font-weight:normal font-stretch:normal line-height:normal font-size-adjust:none font-kerning:auto font-optical-sizing:auto font-feature-settings:normal font-language-override:normal ' +
    'font-variation-settings:normal transition-property:all transition-duration:0s transition-timing-function:ease transition-delay:0s transition-behavior:normal animation-duration:auto animation-timing-function:ease animation-delay:0s animation-iteration-count:1 ' +
    'animation-direction:normal animation-fill-mode:none animation-play-state:running animation-name:none animation-timeline:auto -webkit-text-stroke-width:0px -webkit-text-stroke-color:currentcolor').split(' ')) { const i = x.indexOf(':'); INITIAL.set(x.slice(0, i), x.slice(i + 1)); }
  for (const f of [...BOX_SIDES, ...FLOWS]) { INITIAL.set(`border-${f}-width`, 'medium'); INITIAL.set(`border-${f}-style`, 'none'); INITIAL.set(`border-${f}-color`, 'currentcolor'); }
  const edge = (side) => [`border-${side}-width`, `border-${side}-style`, `border-${side}-color`];
  const IMAGE_PARTS = ['border-image-source', 'border-image-slice', 'border-image-width', 'border-image-outset', 'border-image-repeat'];
  short('border', [...['width', 'style', 'color'].flatMap((w) => BOX_SIDES.map((s) => `border-${s}-${w}`)), ...IMAGE_PARTS],
    (l) => { const v = l.length ? readMixed(edge('top'), l) : null; return v && [...v.flatMap((x) => [x, x, x, x]), ...IMAGE_PARTS.map((k) => INITIAL.get(k))]; },
    (v) => (IMAGE_PARTS.every((k, i) => v[12 + i] === INITIAL.get(k)) && [0, 4, 8].every((i) => v.slice(i, i + 4).every((x) => x === v[i])) ? SHORTHANDS.get('border-top').write([v[0], v[4], v[8]]) : ''));
  for (const w of ['width', 'style', 'color']) four(`border-${w}`, BOX_SIDES.map((s) => `border-${s}-${w}`));
  // (`mask-border` is said as `border-image`, CSS Masking 1, 8.7.)
  for (const [name, PARTS] of [['border-image', IMAGE_PARTS], ['mask-border', IMAGE_PARTS.map((k) => k.replace('border-image', 'mask-border'))]]) short(name, PARTS, (l) => {
    const i = l.findIndex((p) => /^none$/i.test(p) || ['url', 'image'].includes(cssPart(p)[0])), rest = l.filter((p, j) => j !== i), out = PARTS.map((k) => INITIAL.get(k)), seen = [[], [], []];
    if (i >= 0) out[0] = longhandValue(PARTS[0], l[i]);
    let at = 0; const repeat = [];
    for (const p of rest) { if (p === '/') { if (++at > 2) return null; } else if (/^(?:stretch|repeat|round|space)$/i.test(p)) repeat.push(lower(p)); else if (/^(?:fill|auto)$/i.test(p) || ['num', 'pct', 'len', 'math'].includes(cssPart(p)[0])) seen[at].push(cssPart(p)[1]); else return null; }
    // (The slashes need the slice before them and something after them; each piece is checked as its longhand; the
    // image and the repeat do not go inside the pieces, and the repeat is one run.)
    if (at > 0 && seen[0].length === 0) return null;
    if (at > 0 && seen[at].length === 0) return null;
    const inPieces = l.map((p, j) => j !== i && !/^(?:stretch|repeat|round|space)$/i.test(p)), a = inPieces.indexOf(true), b = inPieces.lastIndexOf(true);
    if (i >= 0 && a >= 0 && i > a && i < b) return null;
    const rep = l.map((p) => /^(?:stretch|repeat|round|space)$/i.test(p)), r0 = rep.indexOf(true), r1 = rep.lastIndexOf(true);
    if (r0 >= 0 && (rep.slice(r0, r1 + 1).includes(false) || (a >= 0 && r0 > a && r0 < b))) return null;
    for (let j = 0; j < 3; j++) if (seen[j].length) { const x = longhandValue(PARTS[j + 1], seen[j].join(' ')); if (x === null || WIDE.has(x)) return null; out[j + 1] = x; }
    if (repeat.length) { const x = longhandValue(PARTS[4], repeat.join(' ')); if (x === null || WIDE.has(x)) return null; out[4] = x; }
    return l.length ? out : null;
  }, (v) => {
    const d = PARTS.map((k) => INITIAL.get(k)), out = v[0] === d[0] ? [] : [v[0]];
    if (v[1] !== d[1] || v[2] !== d[2] || v[3] !== d[3]) out.push(v[1] + (v[2] !== d[2] || v[3] !== d[3] ? ` / ${v[2] === d[2] && v[3] !== d[3] ? '' : `${v[2]} `}${v[3] !== d[3] ? `/ ${v[3]}` : ''}`.trimEnd() : ''));
    if (v[4] !== d[4]) out.push(v[4]);
    return out.join(' ') || 'none';
  });
  for (const s of [...BOX_SIDES, ...FLOWS]) anyOrder(`border-${s}`, edge(s));
  for (const a of ['block', 'inline']) {
    for (const w of ['width', 'style', 'color']) two(`border-${a}-${w}`, `border-${a}-start-${w}`, `border-${a}-end-${w}`);
    short(`border-${a}`, ['width', 'style', 'color'].flatMap((w) => [`border-${a}-start-${w}`, `border-${a}-end-${w}`]), (l) => { const v = l.length ? readMixed(edge('top'), l) : null; return v && v.flatMap((x) => [x, x]); }, (v) => ([0, 2, 4].every((i) => v[i] === v[i + 1]) ? SHORTHANDS.get('border-top').write([v[0], v[2], v[4]]) : ''));
    for (const w of ['margin', 'padding', 'scroll-margin', 'scroll-padding', 'inset']) two(`${w}-${a}`, `${w}-${a}-start`, `${w}-${a}-end`);
  }
  for (const w of ['margin', 'padding', 'scroll-margin', 'scroll-padding']) four(w, BOX_SIDES.map((s) => `${w}-${s}`));
  four('inset', BOX_SIDES);
  {
    const R = ['top-left', 'top-right', 'bottom-right', 'bottom-left'].map((c) => `border-${c}-radius`);
    const box = (l) => { if (l.length < 1 || l.length > 4) return null; const v = l.map((p) => longhandValue(R[0], p)); return v.some((x) => x === null || WIDE.has(x)) ? null : [v[0], v[1] ?? v[0], v[2] ?? v[0], v[3] ?? v[1] ?? v[0]]; };
    const tell = (v) => { const n = v[3] !== v[1] ? 4 : v[2] !== v[0] ? 3 : v[1] !== v[0] ? 2 : 1; return v.slice(0, n).join(' '); };
    short('border-radius', R, (l) => { const i = l.indexOf('/'), a = box(i < 0 ? l : l.slice(0, i)), b = i < 0 ? a : box(l.slice(i + 1)); return a && b && a.map((x, j) => (x === b[j] ? x : `${x} ${b[j]}`)); },
      (v) => { const p = v.map((x) => cssParts(x)), a = tell(p.map((x) => x[0])), b = tell(p.map((x) => x[1] ?? x[0])); return a === b ? a : `${a} / ${b}`; });
  }
  {
    // CSS Borders 4: the shapes of the corners (`corner-*-shape`), the radii of a side (`border-<side>-radius`), and
    // both together for all the corners (`corner`), a side (`corner-<side>`) or one corner (`corner-<corner>`).
    const FOUR = ['top-left', 'top-right', 'bottom-right', 'bottom-left'], ONE = [...FOUR, 'start-start', 'start-end', 'end-start', 'end-end'];
    const SIDES = { top: ['top-left', 'top-right'], right: ['top-right', 'bottom-right'], bottom: ['bottom-left', 'bottom-right'], left: ['top-left', 'bottom-left'],
      'block-start': ['start-start', 'start-end'], 'block-end': ['end-start', 'end-end'], 'inline-start': ['start-start', 'end-start'], 'inline-end': ['start-end', 'end-end'] };
    const shapeOf = (c) => `corner-${c}-shape`, radiusOf = (c) => `border-${c}-radius`;
    const radius = (p) => { const x = longhandValue('border-top-left-radius', p); return x === null || WIDE.has(x) || x.includes(' ') ? null : x; };
    // n values for n corners (1, 2 or 4), the missing ones copied as `border-radius` copies them.
    const spread = (l, n) => (n === 4 ? (l.length > 4 ? null : [l[0], l[1] ?? l[0], l[2] ?? l[0], l[3] ?? l[1] ?? l[0]]) : l.length > n ? null : [l[0], l[1] ?? l[0]].slice(0, n));
    const tell = (v) => (v.length === 4 ? (v[3] !== v[1] ? v : v[2] !== v[0] ? v.slice(0, 3) : v[1] !== v[0] ? v.slice(0, 2) : v.slice(0, 1)) : v.length === 2 && v[0] === v[1] ? v.slice(0, 1) : v).join(' ');
    /** The radii of n corners: `across{1,n} [ / down{1,n} ]?`, and for one corner also `across down`. */
    const radiiRead = (l, n) => {
      const at = l.indexOf('/');
      if (at < 0 && n === 1 && l.length === 2) { const x = radius(l[0]), y = radius(l[1]); return x && y ? [x === y ? x : `${x} ${y}`] : null; }
      const a = at < 0 ? l : l.slice(0, at), b = at < 0 ? null : l.slice(at + 1);
      if (a.length === 0 || (b !== null && (b.length === 0 || b.includes('/')))) return null;
      const x = a.map(radius), y = b === null ? x : b.map(radius);
      if (x.includes(null) || y.includes(null)) return null;
      const h = spread(x, n), w = spread(y, n);
      return h && w && h.map((p, i) => (p === w[i] ? p : `${p} ${w[i]}`));
    };
    const radiiWrite = (v) => { const p = v.map((x) => cssParts(x) ?? [x]), a = tell(p.map((x) => x[0])), b = tell(p.map((x) => x[1] ?? x[0])); return a === b ? a : `${a} / ${b}`; };
    const shapesRead = (l, n) => { const v = l.map(cornerShapeValue); return l.length === 0 || v.includes(null) ? null : spread(v, n); };
    const isRound = (x) => x === 'round' || x === 'superellipse(1)';
    for (const [side, cs] of Object.entries(SIDES)) {
      short(`corner-${side}-shape`, cs.map(shapeOf), (l) => shapesRead(l, 2), (v) => tell(v));
      short(`border-${side}-radius`, cs.map(radiusOf), (l) => radiiRead(l, 2), radiiWrite);
    }
    short('corner-shape', FOUR.map(shapeOf), (l) => shapesRead(l, 4), (v) => tell(v));
    // `<shapes> || <radii>`: each a run of its own, one before the other; what is missing takes its first value.
    const both = (name, cs) => short(name, [...cs.map(radiusOf), ...cs.map(shapeOf)], (l) => {
      if (l.length === 0 || l.some((p) => WIDE.has(lower(p)) || p === ',')) return null;
      const shaped = l.map((p) => p !== '/' && cornerShapeValue(p) !== null), first = shaped.indexOf(true), last = shaped.lastIndexOf(true), n = cs.length;
      if (first >= 0 && (shaped.slice(first, last + 1).includes(false) || (first > 0 && last < l.length - 1))) return null;
      const s = first < 0 ? cs.map(() => 'round') : shapesRead(l.slice(first, last + 1), n), rest = first < 0 ? l : [...l.slice(0, first), ...l.slice(last + 1)];
      const r = rest.length === 0 ? cs.map(() => '0px') : radiiRead(rest, n);
      return s && r ? [...r, ...s] : null;
    }, (v) => {
      const n = cs.length, r = v.slice(0, n), s = v.slice(n), round = s.every(isRound), zero = r.every((x) => x === '0px');
      return [...(round ? [] : [tell(s)]), ...(zero && !round ? [] : [n === 1 ? r[0] : radiiWrite(r)])].join(' ');
    });
    both('corner', FOUR);
    for (const [side, cs] of Object.entries(SIDES)) both(`corner-${side}`, cs);
    for (const c of ONE) both(`corner-${c}`, [c]);
  }
  two('overflow', 'overflow-x', 'overflow-y'); two('overscroll-behavior', 'overscroll-behavior-x', 'overscroll-behavior-y');
  two('gap', 'row-gap', 'column-gap'); short('contain-intrinsic-size', ['contain-intrinsic-width', 'contain-intrinsic-height'], (l) => {
    // One or two values, each `auto? [ none | <length> ]`; the second is the first when missing.
    const out = [];
    for (let i = 0; i < l.length; i++) {
      if (WIDE.has(lower(l[i]))) return null;
      const g = lower(l[i]) === 'auto' ? [l[i], l[++i]] : [l[i]];
      if (g.includes(undefined)) return null;
      const x = intrinsicValue(g);
      if (x === null) return null;
      out.push(x);
    }
    return out.length < 1 || out.length > 2 ? null : [out[0], out[1] ?? out[0]];
  }, ([x, y]) => (x === y ? x : `${x} ${y}`));
  anyOrder('outline', ['outline-width', 'outline-style', 'outline-color'], 1, 1);
  // (CSS Gaps 1: the rules of both gaps, each a list; `rule` is both, `rule-width` and its like both of one kind.)
  for (const g of ['column', 'row']) short(`${g}-rule`, [`${g}-rule-width`, `${g}-rule-style`, `${g}-rule-color`], gapRuleRead, gapRuleWrite);
  short('rule', ['column-rule-width', 'column-rule-style', 'column-rule-color', 'row-rule-width', 'row-rule-style', 'row-rule-color'], (l, v) => { const x = gapRuleRead(l, v); return x === null ? null : [...x, ...x]; },
    (v) => (v.slice(0, 3).every((x, i) => x === v[i + 3]) ? gapRuleWrite(v.slice(0, 3)) : ''));
  // (Where the rules stop: `cap` at the ends, `junction` at the crossings; `start` and `end` each say both.)
  const sameAll = (name, parts) => short(name, parts, (l, v) => { if (l.length !== 1) return null; const x = longhandValue(parts[0], l[0]); return x === null || WIDE.has(x) ? null : parts.map(() => x); }, (v) => (v.every((x) => x === v[0]) ? v[0] : ''));
  const insetRead = (l) => {
    const groups = [[]];
    for (const t of l) { if (t === '/') groups.push([]); else groups.at(-1).push(t); }
    if (groups.length > 2 || groups.some((g) => g.length < 1 || g.length > 2)) return null;
    const v = groups.map((g) => g.map((t) => { const x = longhandValue('column-rule-inset-cap-start', t); return x === null || WIDE.has(x) ? null : x; }));
    if (v.flat().includes(null)) return null;
    const cap = [v[0][0], v[0][1] ?? v[0][0]], junction = v[1] ? [v[1][0], v[1][1] ?? v[1][0]] : cap;
    return [...cap, ...junction];
  };
  const insetWrite = (v) => (v.every((x) => x === v[0]) ? v[0] : `${v[0]} ${v[1]} / ${v[2]} ${v[3]}`);
  const both = (name, parts, read, write) => short(name, parts, (l, v) => { const x = read(l, v); return x === null ? null : [...x, ...x]; }, (v) => { const n = v.length / 2; return v.slice(0, n).every((x, i) => x === v[i + n]) ? write(v.slice(0, n)) : ''; });
  const pairRead = (part) => (l) => { if (l.length < 1 || l.length > 2) return null; const x = l.map((t) => longhandValue(part, t)); return x.some((t) => t === null || WIDE.has(t)) ? null : [x[0], x[1] ?? x[0]]; }, pairWrite = ([x, y]) => (x === y ? x : `${x} ${y}`);
  const R = (g, p) => `${g}-rule-inset-${p}`;
  for (const g of ['column', 'row']) {
    two(`${g}-rule-inset-cap`, R(g, 'cap-start'), R(g, 'cap-end'));
    two(`${g}-rule-inset-junction`, R(g, 'junction-start'), R(g, 'junction-end'));
    sameAll(`${g}-rule-inset-start`, [R(g, 'cap-start'), R(g, 'junction-start')]);
    sameAll(`${g}-rule-inset-end`, [R(g, 'cap-end'), R(g, 'junction-end')]);
    short(`${g}-rule-inset`, ['cap-start', 'cap-end', 'junction-start', 'junction-end'].map((p) => R(g, p)), insetRead, insetWrite);
  }
  both('rule-inset-cap', [R('column', 'cap-start'), R('column', 'cap-end'), R('row', 'cap-start'), R('row', 'cap-end')], pairRead(R('column', 'cap-start')), pairWrite);
  both('rule-inset-junction', [R('column', 'junction-start'), R('column', 'junction-end'), R('row', 'junction-start'), R('row', 'junction-end')], pairRead(R('column', 'junction-start')), pairWrite);
  sameAll('rule-inset-start', [R('column', 'cap-start'), R('column', 'junction-start'), R('row', 'cap-start'), R('row', 'junction-start')]);
  sameAll('rule-inset-end', [R('column', 'cap-end'), R('column', 'junction-end'), R('row', 'cap-end'), R('row', 'junction-end')]);
  both('rule-inset', ['column', 'row'].flatMap((g) => ['cap-start', 'cap-end', 'junction-start', 'junction-end'].map((p) => R(g, p))), insetRead, insetWrite);
  sameAll('rule-break', ['column-rule-break', 'row-rule-break']);
  sameAll('rule-visibility-items', ['column-rule-visibility-items', 'row-rule-visibility-items']);
  for (const w of ['width', 'style', 'color']) short(`rule-${w}`, [`column-rule-${w}`, `row-rule-${w}`], (l, v) => { const x = longhandValue(`column-rule-${w}`, v); return x === null || WIDE.has(x) ? null : [x, x]; }, ([a, b]) => (a === b ? a : ''));
  anyOrder('-webkit-text-stroke', ['-webkit-text-stroke-width', '-webkit-text-stroke-color']);
  anyOrder('flex-flow', ['flex-direction', 'flex-wrap']);
  anyOrder('text-decoration', ['text-decoration-line', 'text-decoration-thickness', 'text-decoration-style', 'text-decoration-color'], 4);
  anyOrder('text-emphasis', ['text-emphasis-color', 'text-emphasis-style'], 3, 1);
  // CSS Multicol 2: `<'column-width'> || <'column-count'> [ / <'column-height'> ]?`; a bare 0 is a width (a count is at least 1).
  // `offset` (CSS Motion 1): `[ <'offset-position'>? [ <'offset-path'> [ <'offset-distance'> || <'offset-rotate'> ]? ]? ]! [ / <'offset-anchor'> ]?`.
  short('offset', ['offset-position', 'offset-path', 'offset-distance', 'offset-rotate', 'offset-anchor'], (l) => {
    if (l.some((p) => WIDE.has(lower(p)) || p === ',')) return null;
    const cut = l.indexOf('/'), head = cut < 0 ? l : l.slice(0, cut), tail = cut < 0 ? [] : l.slice(cut + 1);
    if (cut >= 0 && (tail.length === 0 || tail.includes('/'))) return null;
    const anchor = cut < 0 ? 'auto' : longhandValue('offset-anchor', tail.join(' '));
    if (anchor === null || head.length === 0) return null;
    const pathStart = (p) => /^(?:none|content-box|padding-box|border-box|fill-box|stroke-box|view-box)$/i.test(p) || (/^[a-z-]+\(/i.test(p) && !MATH.test(p));
    const at = head.findIndex(pathStart), lead = at < 0 ? head : head.slice(0, at);
    const place = lead.length === 0 ? 'normal' : longhandValue('offset-position', lead.join(' '));
    if (place === null) return null;
    if (at < 0) return [place, 'none', '0px', 'auto', anchor];
    // The path: a shape or a box, or both.
    let n = 1;
    if (at + 1 < head.length && pathStart(head[at + 1]) && longhandValue('offset-path', `${head[at]} ${head[at + 1]}`) !== null) n = 2;
    const path = longhandValue('offset-path', head.slice(at, at + n).join(' '));
    if (path === null) return null;
    const rest = head.slice(at + n), d = rest.findIndex((p) => longhandValue('offset-distance', p) !== null);
    const distance = d < 0 ? '0px' : longhandValue('offset-distance', rest[d]), turn = d < 0 ? rest : [...rest.slice(0, d), ...rest.slice(d + 1)];
    if (turn.length > 2 || (d > 0 && d < rest.length - 1 && turn.length === 2)) return null;
    const rotate = turn.length === 0 ? 'auto' : longhandValue('offset-rotate', turn.join(' '));
    return rotate === null ? null : [place, path, distance, rotate, anchor];
  }, ([place, path, distance, rotate, anchor]) => {
    const moved = !/^0(?:px)?$/.test(distance), turned = !/^auto(?: 0(?:deg|rad|grad|turn))?$/.test(rotate);
    const l = [...(place !== 'normal' ? [place] : []), ...(path !== 'none' || moved || turned || place === 'normal' ? [path] : []), ...(moved ? [distance] : []), ...(turned ? [rotate] : [])];
    return `${l.join(' ')}${anchor !== 'auto' ? ` / ${anchor}` : ''}`;
  });
  short('columns', ['column-width', 'column-count', 'column-height'], (l) => {
    const at = l.indexOf('/'), head = at < 0 ? l : l.slice(0, at), tail = at < 0 ? [] : l.slice(at + 1);
    if (head.length < 1 || head.length > 2 || (at >= 0 && tail.length !== 1) || l.some((p) => WIDE.has(lower(p)))) return null;
    const width = (p) => longhandValue('column-width', p), count = (p) => { const x = longhandValue('column-count', p); return x === null || x === '0' ? null : x; };
    let best = null;
    // Each part is the width, the count or `auto` (whichever is left); the first way that works wins.
    const ways = head.length === 1 ? [['w'], ['c']] : [['w', 'c'], ['c', 'w']];
    for (const way of ways) {
      let w = 'auto', c = 'auto', ok = true;
      head.forEach((p, i) => {
        if (lower(p) === 'auto') return;
        const x = way[i] === 'w' ? width(p) : count(p);
        if (x === null || x === 'auto') ok = false; else if (way[i] === 'w') w = x; else c = x;
      });
      if (ok) { best = [w, c]; break; }
    }
    if (best === null) return null;
    const h = tail.length ? longhandValue('column-height', tail[0]) : 'auto';
    return h === null ? null : [...best, h];
  }, ([w, c, h]) => { const l = [w, c].filter((x) => x !== 'auto'); return `${l.length ? l.join(' ') : 'auto'}${h === 'auto' ? '' : ` / ${h}`}`; });
  short('marker', ['marker-start', 'marker-mid', 'marker-end'], (l) => { const x = l.length === 1 ? longhandValue('marker-start', l[0]) : null; return x === null ? null : [x, x, x]; }, ([a, b, c]) => (a === b && b === c ? a : ''));
  short('list-style', ['list-style-position', 'list-style-image', 'list-style-type'], (l) => {
    let nones = 0, pos = null, image = null, type = null;
    for (const p of l) {
      const k = lower(p), c = cssPart(p)[0];
      if (k === 'none') nones++;
      else if (pos === null && (k === 'inside' || k === 'outside')) pos = k;
      else if (image === null && (c === 'url' || c === 'image')) image = cssPart(p)[1];
      else if (type === null && (c === 'ident' || c === 'string' || c === 'fn') && !WIDE.has(k)) type = cssPart(p)[1]; else return null;
    }
    if (l.length === 0 || nones + (image !== null) + (type !== null) > 2) return null;
    if (nones) { type ??= 'none'; image ??= 'none'; }
    return [pos ?? 'outside', image ?? 'none', type ?? 'disc'];
  }, ([p, i, t]) => [p === 'outside' ? '' : p, i === 'none' ? '' : i, t === 'disc' ? '' : t].filter(Boolean).join(' ') || 'disc');
  short('flex', ['flex-grow', 'flex-shrink', 'flex-basis'], (l) => {
    const k = lower(l[0] ?? '');
    if (l.length === 1 && k === 'none') return ['0', '0', 'auto'];
    let grow = null, shrink = null, basis = null;
    for (let i = 0; i < l.length; i++) {
      const n = cssPart(l[i])[0] === 'num' || (cssPart(l[i])[0] === 'math' && grow === null && !/px|em|%|v[wh]|rem/.test(l[i]));
      if (n && grow === null) { grow = longhandValue('flex-grow', l[i]); if (grow === null) return null; if (l[i + 1] !== undefined && cssPart(l[i + 1])[0] === 'num') { shrink = longhandValue('flex-shrink', l[++i]); if (shrink === null) return null; } } else if (basis === null && !WIDE.has(lower(l[i]))) { basis = longhandValue('flex-basis', l[i]); if (basis === null) return null; } else return null;
    }
    return l.length ? [grow ?? '1', shrink ?? '1', basis ?? (grow === null ? 'auto' : '0%')] : null;
  }, (v) => v.join(' '));
  for (const [n, a, b] of [['place-content', 'align-content', 'justify-content'], ['place-items', 'align-items', 'justify-items'], ['place-self', 'align-self', 'justify-self']]) {
    // (`first baseline`, `safe center` are one value.)
    short(n, [a, b], (l) => { const g = []; for (const p of l) { if (p === ',' || p === '/' || WIDE.has(lower(p))) return null; if (g.length && /^(?:first|last|safe|unsafe|legacy)$/i.test(g.at(-1))) g[g.length - 1] += ` ${lower(p)}`; else g.push(lower(p)); } return g.length < 1 || g.length > 2 ? null : [g[0], g[1] ?? (n === 'place-content' && /baseline/.test(g[0]) ? 'start' : g[0])]; }, ([x, y]) => (x === y ? x : `${x} ${y}`));
  }
  {
    const lines = (name, parts) => short(name, parts, (l) => {
      const g = [[]];
      for (const p of l) if (p === '/') g.push([]); else if (p === ',') return null; else g.at(-1).push(cssPart(p)[0] === 'ident' && /^(?:auto|span)$/i.test(p) ? lower(p) : cssPart(p)[1]);
      if (g.length > parts.length || g.some((x) => x.length === 0)) return null;
      const v = g.map((x) => x.join(' ')), same = (x) => (/^-?[a-z_\u0080-\uffff][\w\u0080-\uffff-]*$/i.test(x) && x !== 'auto' ? x : 'auto');
      if (parts.length === 2) return [v[0], v[1] ?? same(v[0])];
      const b = v[1] ?? same(v[0]), c = v[2] ?? same(v[0]);
      return [v[0], b, c, v[3] ?? same(b)];
    }, (v) => { const same = (x) => (/^-?[a-z_\u0080-\uffff][\w\u0080-\uffff-]*$/i.test(x) && x !== 'auto' ? x : 'auto'), l = [...v]; if (l.length === 4 && l[3] === same(l[1])) l.pop(); if (l.length === 3 && l[2] === same(l[0])) l.pop(); if (l.length === 2 && l[1] === same(l[0])) l.pop(); return l.join(' / '); });
    lines('grid-row', ['grid-row-start', 'grid-row-end']); lines('grid-column', ['grid-column-start', 'grid-column-end']); lines('grid-area', ['grid-row-start', 'grid-column-start', 'grid-row-end', 'grid-column-end']);
  }
  short('container', ['container-name', 'container-type'], (l) => { const i = l.indexOf('/'); if (l.length === 0 || i === 0 || i === l.length - 1 || l.indexOf('/', i + 1) >= 0) return null; const n = longhandValue('container-name', (i < 0 ? l : l.slice(0, i)).join(' ')), t = i < 0 ? 'normal' : longhandValue('container-type', l.slice(i + 1).join(' ')); return n === null || t === null || WIDE.has(n) || WIDE.has(t) ? null : [n, t]; }, ([n, t]) => (t === 'normal' ? n : `${n} / ${t}`));
  // (CSS Fonts 4, 3.8: `none | [weight || [style | oblique-only] || small-caps || position]`; what is not said is `none`.)
  short('font-synthesis', ['font-synthesis-weight', 'font-synthesis-style', 'font-synthesis-small-caps', 'font-synthesis-position'], (l) => {
    const w = l.map(lower);
    if (w.length === 1 && w[0] === 'none') return ['none', 'none', 'none', 'none'];
    const out = ['none', 'none', 'none', 'none'], at = { weight: 0, style: 1, 'oblique-only': 1, 'small-caps': 2, position: 3 };
    for (const x of w) { const i = Object.hasOwn(at, x) ? at[x] : -1; if (i < 0 || out[i] !== 'none') return null; out[i] = x === 'oblique-only' ? x : 'auto'; }
    return w.length ? out : null;
  }, (v) => { if (v.some((x, i) => x !== 'none' && x !== 'auto' && !(i === 1 && x === 'oblique-only'))) return ''; return ['weight', v[1] === 'oblique-only' ? 'oblique-only' : 'style', 'small-caps', 'position'].filter((x, i) => v[i] !== 'none').join(' ') || 'none'; });
  {
    const C = new Map([['normal', ['collapse', 'wrap']], ['pre', ['preserve', 'nowrap']], ['pre-wrap', ['preserve', 'wrap']], ['pre-line', ['preserve-breaks', 'wrap']], ['nowrap', ['collapse', 'nowrap']]]), P = ['white-space-collapse', 'text-wrap-mode'];
    short('white-space', P, (l) => (l.length === 1 && C.get(lower(l[0]))) || (l.length && (() => { const got = [null, null]; for (const p of l) { const i = P.findIndex((k, j) => got[j] === null && longhandValue(k, p) !== null); if (i < 0) return null; got[i] = lower(p); } return [got[0] ?? 'collapse', got[1] ?? 'wrap']; })()) || null,
      (v) => { for (const [k, c] of C) if (c[0] === v[0] && c[1] === v[1]) return k; return v[0] === 'collapse' ? v[1] : v[1] === 'wrap' ? v[0] : v.join(' '); });
  }
  short('text-wrap', ['text-wrap-mode', 'text-wrap-style'], (l) => { const got = [null, null]; for (const p of l) { const i = ['text-wrap-mode', 'text-wrap-style'].findIndex((k, j) => got[j] === null && longhandValue(k, p) !== null); if (i < 0) return null; got[i] = lower(p); } return l.length ? [got[0] ?? 'wrap', got[1] ?? 'auto'] : null; }, ([m, s]) => (s === 'auto' ? m : m === 'wrap' ? s : `${m} ${s}`));

  // -- position, background

  short('background-position', ['background-position-x', 'background-position-y'], (l) => { const p = layersOf(l)?.map(readPosition); return !p || p.includes(null) ? null : [p.map((x) => x[0]).join(', '), p.map((x) => x[1]).join(', ')]; },
    ([x, y]) => { const a = listOf(x), b = listOf(y); return a.length !== b.length ? '' : a.map((p, i) => placePair(p, b[i])).join(', '); });
  const LAYER = ['background-image', 'background-position-x', 'background-position-y', 'background-size', 'background-repeat', 'background-attachment', 'background-origin', 'background-clip'];
  const CLIP_WORDS = /^(?:border-area|text)$/i;
  // CSS Masking 1: `mask` takes layers like `background`; it also puts `mask-border` back to its first values.
  {
    const MASK = ['mask-image', 'mask-position', 'mask-size', 'mask-repeat', 'mask-origin', 'mask-clip', 'mask-composite', 'mask-mode'];
    const MASK_BORDER = ['mask-border-source', 'mask-border-slice', 'mask-border-width', 'mask-border-outset', 'mask-border-repeat'];
    const FIRST = ['none', '0% 0%', 'auto', 'repeat', 'border-box', 'border-box', 'add', 'match-source'];
    const BOX = /^(?:border-box|padding-box|content-box|fill-box|stroke-box|view-box)$/i;
    short('mask', [...MASK, ...MASK_BORDER], (l) => {
      const layers = layersOf(l);
      if (layers === null) return null;
      const cols = MASK.map(() => []);
      for (const parts of layers) {
        const v = MASK.map(() => null), boxes = [];
        for (let i = 0; i < parts.length; i++) {
          const p = parts[i], w = lower(p);
          if (WIDE.has(w)) return null;
          if (v[1] === null && isPlace(p)) {
            let e = i;
            while (e < parts.length && e < i + 4 && parts[e] !== '/' && isPlace(parts[e])) e++;
            const at = longhandValue('mask-position', parts.slice(i, e).join(' '));
            if (at === null) return null;
            v[1] = at; i = e - 1;
            if (parts[e] === '/') { let z = longhandValue('mask-size', parts.slice(e + 1, e + 3).join(' ')), used = 2; if (z === null || parts.length < e + 3 || /^(?:cover|contain)\b|\b(?:cover|contain)$/.test(z) && z.includes(' ')) { z = longhandValue('mask-size', parts[e + 1] ?? ''); used = 1; } if (z === null) return null; v[2] = z; i = e + used; }
            continue;
          }
          if (v[3] === null) { const two_ = parts[i + 1] !== undefined ? longhandValue('mask-repeat', `${p} ${parts[i + 1]}`) : null, one = longhandValue('mask-repeat', p); if (two_ !== null && one !== null) { v[3] = two_; i++; continue; } if (one !== null) { v[3] = one; continue; } }
          if (BOX.test(p)) { boxes.push(w); if (boxes.length > 2) return null; continue; }
          if (w === 'no-clip') { if (v[5] !== null) return null; v[5] = w; continue; }
          const k = [0, 6, 7].find((j) => v[j] === null && longhandValue(MASK[j], p) !== null);
          if (k === undefined || (k === 7 && w === 'auto')) return null;
          v[k] = longhandValue(MASK[k], p);
        }
        if (boxes.length === 2 && v[5] !== null) return null;
        if (boxes.length) { v[4] = boxes[0]; v[5] ??= boxes[1] ?? boxes[0]; }
        MASK.forEach((k, j) => cols[j].push(v[j] ?? FIRST[j]));
      }
      return [...cols.map((c) => c.join(', ')), ...MASK_BORDER.map((k) => INITIAL.get(k))];
    }, (v) => {
      if (MASK_BORDER.some((k, i) => v[8 + i] !== INITIAL.get(k))) return '';
      const cols = v.slice(0, 8).map(listOf), n = cols[0].length;
      if (cols.some((c) => c.length !== n)) return '';
      return cols[0].map((_, i) => {
        const x = cols.map((c) => c[i]), out = [];
        if (x[0] !== 'none') out.push(x[0]);
        if (x[1] !== FIRST[1] || x[2] !== FIRST[2]) out.push(x[1]);
        if (x[2] !== FIRST[2]) out.push(`/ ${x[2]}`);
        if (x[3] !== FIRST[3]) out.push(x[3]);
        if (x[4] === x[5]) { if (x[4] !== 'border-box') out.push(x[4]); } else if (x[4] === 'border-box' && x[5] === 'no-clip') out.push('no-clip'); else out.push(x[4], x[5]);
        if (x[6] !== FIRST[6]) out.push(x[6]);
        if (x[7] !== FIRST[7]) out.push(x[7]);
        return out.join(' ') || 'none';
      }).join(', ');
    });
  }
  short('background', [...LAYER, 'background-color'], (l) => {
    const layers = layersOf(l);
    if (layers === null) return null;
    const cols = LAYER.map(() => []);
    let ink = 'transparent';
    for (const [n, parts] of layers.entries()) {
      const v = LAYER.map(() => null), clips = [];
      let color = null;
      for (let i = 0; i < parts.length; i++) {
        const p = parts[i];
        if (v[1] === null && isPlace(p)) {
          let e = i;
          while (e < parts.length && e < i + 4 && parts[e] !== '/' && isPlace(parts[e])) e++;
          const at = readPosition(parts.slice(i, e));
          if (at === null) return null;
          [v[1], v[2]] = at;
          i = e - 1;
          if (parts[e] === '/') { let z = longhandValue(LAYER[3], parts.slice(e + 1, e + 3).join(' ')), used = 2; if (z === null || parts.length < e + 3) { z = longhandValue(LAYER[3], parts[e + 1] ?? ''); used = 1; } if (z === null) return null; v[3] = z; i = e + used; }
          continue;
        }
        if (v[4] === null) { const two_ = parts[i + 1] !== undefined ? longhandValue(LAYER[4], `${p} ${parts[i + 1]}`) : null, one = longhandValue(LAYER[4], p); if (two_ !== null && one !== null) { v[4] = two_; i++; continue; } if (one !== null && !WIDE.has(one)) { v[4] = one; continue; } }
        if (CLIP_WORDS.test(p)) { const w = lower(p); if (clips.includes(w)) return null; clips.push(w); continue; }
        const k = [0, 5, 6, 7].find((j) => v[j] === null && !WIDE.has(lower(p)) && longhandValue(LAYER[j], p) !== null);
        if (k !== undefined) { v[k] = longhandValue(LAYER[k], p); continue; }
        if (color === null && n === layers.length - 1 && !WIDE.has(lower(p))) { color = longhandValue('background-color', p); if (color !== null) { ink = color; continue; } }
        return null;
      }
      // (`border-area` and `text` are of the clip, with at most one box before them, which is then the origin;
      // `border-area` alone puts the origin at the border box: CSS Backgrounds 4.)
      if (clips.length) { if (v[7] !== null) return null; v[7] = clips.length === 2 ? 'border-area text' : clips[0]; if (v[6] === null && clips.includes('border-area')) v[6] = 'border-box'; }
      if (v[6] !== null && v[7] === null) v[7] = v[6];
      LAYER.forEach((name, j) => cols[j].push(v[j] ?? INITIAL.get(name)));
    }
    return [...cols.map((c) => c.join(', ')), ink];
  }, (v) => {
    const cols = v.slice(0, 8).map(listOf), n = cols[0].length;
    if (cols.some((c) => c.length !== n)) return '';
    return cols[0].map((_, i) => {
      const x = cols.map((c) => c[i]), out = [], d = LAYER.map((k) => INITIAL.get(k));
      if (x[0] !== d[0]) out.push(x[0]);
      if (x[1] !== d[1] || x[2] !== d[2] || x[3] !== d[3]) out.push(placePair(x[1], x[2]));
      if (x[3] !== d[3]) out.push(`/ ${x[3]}`);
      if (x[4] !== d[4]) out.push(x[4]);
      if (x[5] !== d[5]) out.push(x[5]);
      if (/border-area/.test(x[7]) && x[6] === 'border-box') out.push(x[7]); else if (x[6] !== d[6] || x[7] !== d[7]) { out.push(x[6]); if (x[7] !== x[6]) out.push(x[7]); }
      if (i === n - 1 && v[8] !== 'transparent') out.push(v[8]);
      return out.join(' ') || 'none';
    }).join(', ');
  });

  // -- fonts

  const VARIANTS = ['ligatures', 'caps', 'alternates', 'numeric', 'east-asian', 'position', 'emoji'].map((k) => `font-variant-${k}`);
  short('font-variant', VARIANTS, (l) => {
    if (l.length === 1 && /^normal$/i.test(l[0])) return VARIANTS.map(() => 'normal');
    if (l.length === 1 && /^none$/i.test(l[0])) return VARIANTS.map((k, i) => (i ? 'normal' : 'none'));
    const got = VARIANTS.map(() => '');
    for (const p of l) { if (/^(?:normal|none)$/i.test(p) || WIDE.has(lower(p))) return null; const i = VARIANTS.findIndex((k) => longhandValue(k, p) !== null), x = i < 0 ? null : longhandValue(VARIANTS[i], `${got[i]} ${p}`); if (x === null) return null; got[i] = x; }
    return l.length ? got.map((x) => x || 'normal') : null;
  }, (v) => (v.every((x) => x === 'normal') ? 'normal' : v[0] === 'none' ? (v.slice(1).every((x) => x === 'normal') ? 'none' : '') : v.filter((x) => x !== 'normal').join(' ')));
  // (In `font` a width is a keyword: a percentage that is one is written as it, CSS Fonts 4, 2.8.)
  const STRETCH_WORDS = { 50: 'ultra-condensed', 62.5: 'extra-condensed', 75: 'condensed', 87.5: 'semi-condensed', 100: 'normal', 112.5: 'semi-expanded', 125: 'expanded', 150: 'extra-expanded', 200: 'ultra-expanded' };
  const stretchWord = (t) => { if (/^[a-z-]+$/i.test(t)) return t; const m = /^(?:calc\(\s*)?([\d.]+)%(?:\s*\))?$/i.exec(t); return m === null || (m[0].startsWith('calc') !== m[0].endsWith(')')) ? null : STRETCH_WORDS[+m[1]] ?? null; };
  const FONT_RESET = ['font-size-adjust', 'font-kerning', 'font-optical-sizing', 'font-feature-settings', 'font-language-override', 'font-variation-settings'];
  const FONT_PARTS = ['font-style', ...VARIANTS, 'font-weight', 'font-stretch', 'font-size', 'line-height', 'font-family', ...FONT_RESET];
  short('font', FONT_PARTS, (l) => {
    const v = new Map();
    let i = 0;
    for (; i < l.length; i++) {
      const p = l[i], k = lower(p);
      if (k === 'normal') continue;
      if (longhandValue('font-size', p) !== null && !WIDE.has(k) && !(cssPart(p)[0] === 'num' && +p !== 0)) break;
      if (!v.has('font-style') && longhandValue('font-style', p) !== null && cssPart(p)[0] === 'ident') { let s = k; if (k === 'oblique' && cssPart(l[i + 1] ?? '')[0] === 'angle') { if (longhandValue('font-style', `oblique ${l[i + 1]}`) === null) return null; s += ` ${cssPart(l[++i])[1]}`; } v.set('font-style', s); } else if (!v.has('font-variant-caps') && k === 'small-caps') v.set('font-variant-caps', k);
      else if (!v.has('font-weight') && longhandValue('font-weight', p) !== null) v.set('font-weight', longhandValue('font-weight', p)); else if (!v.has('font-stretch') && cssPart(p)[0] === 'ident' && longhandValue('font-stretch', p) !== null) v.set('font-stretch', k); else return null;
    }
    if (i > 4 || l[i] === undefined) return null;
    v.set('font-size', longhandValue('font-size', l[i++]));
    if (l[i] === '/') { const h = longhandValue('line-height', l[i + 1] ?? ''); if (h === null) return null; v.set('line-height', h); i += 2; }
    const family = fontFamily(l.slice(i));
    if (family === null) return null;
    v.set('font-family', family);
    return FONT_PARTS.map((k) => v.get(k) ?? INITIAL.get(k));
  }, (v) => {
    const at = (k) => v[FONT_PARTS.indexOf(k)];
    if (FONT_RESET.some((k) => at(k) !== INITIAL.get(k)) || VARIANTS.some((k) => at(k) !== 'normal' && !(k === 'font-variant-caps' && at(k) === 'small-caps')) || stretchWord(at('font-stretch')) === null) return '';
    const out = ['font-style', 'font-variant-caps', 'font-weight', 'font-stretch'].map((k) => (k === 'font-stretch' ? stretchWord(at(k)) : at(k))).filter((x) => x !== 'normal');
    out.push(at('font-size'));
    if (at('line-height') !== 'normal') out.push('/', at('line-height'));
    return [...out, at('font-family')].join(' ');
  });
  // -- transitions, animations

  layered('transition', ['transition-property', 'transition-duration', 'transition-timing-function', 'transition-delay', 'transition-behavior'], [1, 3, 2, 4, 0], 0);
  // (Without its end, a range ends at the end of the same range name, else at `normal`.)
  short('animation-range', ['animation-range-start', 'animation-range-end'], (l) => {
    const starts = [], ends = [];
    for (const g of layersOf(l) ?? [null]) {
      if (g === null) return null;
      const a = cssRangeAt(g, 0), b = a === null ? null : cssRangeAt(g, a.n);
      if (a === null || (b === null ? a.n : a.n + b.n) !== g.length) return null;
      starts.push(cssRangeText(a, false));
      ends.push(b === null ? a.name ?? 'normal' : cssRangeText(b, true));
    }
    return [starts.join(', '), ends.join(', ')];
  }, ([a, b]) => {
    // (Computed values come with their sums worked out: `calc(0%)` is now `0%`, which goes without saying.)
    const x = listOf(cssRangeValue('animation-range-start', a) ?? a), y = listOf(cssRangeValue('animation-range-end', b) ?? b);
    if (x.length !== y.length) return '';
    return x.map((s, i) => { const name = CSS_RANGE_NAMES.has(lower(s.split(' ')[0])) ? lower(s.split(' ')[0]) : null, e = y[i]; return e === (name ?? 'normal') || (name === null && e === '100%') ? s : `${s} ${e}`; }).join(', ');
  });
  layered('animation', ['animation-duration', 'animation-timing-function', 'animation-delay', 'animation-iteration-count', 'animation-direction', 'animation-fill-mode', 'animation-play-state', 'animation-name'], [0, 2, 1, 3, 4, 5, 6, 7]);
  {
    // CSS Animations 2: `animation` also puts back `animation-timeline` and `animation-range-*`, which it cannot say
    // ("reset-only sub-properties"); when they are not what it puts back, it cannot be written as one.
    const a = SHORTHANDS.get('animation'), { read, write } = a, reset = ['auto', 'normal', 'normal'];
    a.parts = [...a.parts, 'animation-timeline', 'animation-range-start', 'animation-range-end'];
    a.read = (l, v) => { const r = read(l, v); return r === null ? null : [...r, ...reset]; };
    a.write = (v) => (v.length > 8 && v.slice(8).some((x, i) => x !== reset[i]) ? '' : write(v.slice(0, 8)));
  }

  // Shorthands that stay one piece: what they hold is kept as it was written.
  for (const k of 'grid grid-template offset scroll-timeline view-timeline position-try caret text-box rule -webkit-mask-box-image line-clamp font-palette'.split(' ')) if (!GRAMMAR.has(k)) GRAMMAR.set(k, 'any');
  for (const [name, s] of SHORTHANDS) for (const k of s.parts) { if (!IN_SHORT.has(k)) IN_SHORT.set(k, []); IN_SHORT.get(k).push(name); }
  for (const l of IN_SHORT.values()) l.sort((a, b) => SHORTHANDS.get(b).parts.length - SHORTHANDS.get(a).parts.length);
}
if (NEW_CSS) defineShorthands();
const WHOLE = new Set('grid grid-template offset scroll-timeline view-timeline position-try animation-range caret text-box rule'.split(' '));
/** All properties: what `in` and `CSS.supports` know. */
const KNOWN_CSS = (CSS_.known ??= new Set([...GRAMMAR.keys(), ...SHORTHANDS.keys(), ...ALIASES.keys(), 'all']));
/** The longhands in the order of `getComputedStyle`. */
/** (Made when first asked for: most pages never list a computed style.) */
const computedNamesList = () => (CSS_.computed ??= [...GRAMMAR.keys()].filter((k) => !WHOLE.has(k)).sort((a, b) => ((a[0] === '-') !== (b[0] === '-') ? (a[0] === '-' ? 1 : -1) : a < b ? -1 : 1)));

/** The value of a longhand, or the values of the longhands of a shorthand (a list of pairs); null = refused. Remembered. */
const seenValues = CSS_.seen;
function cssTaken(k, v) {
  let seen = seenValues.get(k);
  if (seen === undefined) seenValues.set(k, seen = new Map());
  const known = seen.get(v);
  if (known !== undefined) return known;
  // The most common ones, quickly: `12px`, `0.5`, `50%`, and simple functions with numbers.
  const c = v.charCodeAt(0);
  if (((c >= 48 && c <= 57) || c === 45) && k !== 'font-weight') {
    const g = grammarOf(k), m = g === null || g.any || k === 'rotate' || k === 'background-size' || k === 'mask-size' ? null : PLAIN_NUMBER.exec(v);
    if (m !== null && g.quick(m[1], c === 45) && (m[1] !== '%' || !SHARE.test(k)) && (v.length < 8 || !v.includes('.') || v.replace(/\D/g, '').length < 7)) { if (seen.size < 1000) seen.set(v, v); return v; }
  } else if (v.length > 12 && v.charCodeAt(v.length - 1) === 41 && GRAMMAR.get(k) === 'none fn {1,99}' && PLAIN_FUNCTIONS.test(v) && !(v.includes('0') && /[( ]0[,)]/.test(v))) return v;
  const out = readCssValue(k, v);
  if (seen.size >= 1000) seen.clear();
  if (v.length < 500) seen.set(v, out);
  return out;
}
const PLAIN_NUMBER = /^-?(?:0|[1-9]\d*)(?:\.\d{0,5}[1-9])?(px|%|em|rem|vh|vw|s|ms|deg)?$/;
const PLAIN_FUNCTIONS = /^(?:(?:translate(?:3d|[XYZ])?|scale(?:3d|[XYZ])?|rotate(?:3d|[XYZ])?|skew[XY]?|matrix(?:3d)?)\(-?\d+(?:\.\d{1,6})?(?:px|%|em|deg)?(?:, -?\d+(?:\.\d{1,6})?(?:px|%|em|deg)?)*\)(?: (?=[a-z])|$))+$/;
const HAS_VAR = /(?:^|[^\w-])(?:var|env|attr|if|inherit|--[\w-]+)\(/i;
/** Outside a custom property, a `{}` block may only be a whole fallback of a substitution (`var(--x, {a, b})`): CSS Values 5. */
function wholeBlocks(v) {
  let q = '';
  for (let i = 0; i < v.length; i++) {
    const c = v[i];
    if (c === '\\') { i++; continue; }
    if (q) { if (c === q) q = ''; continue; }
    if (c === '"' || c === "'") { q = c; continue; }
    if (c !== '{') continue;
    let d = 0, j = i;
    for (; j < v.length; j++) { if (v[j] === '{') d++; else if (v[j] === '}' && --d === 0) break; }
    if (!/,\s*$/.test(v.slice(0, i)) || !/^\s*\)/.test(v.slice(j + 1))) return false;
    i = j;
  }
  return true;
}
function readCssValue(k, v) {
  if (k.startsWith('--')) return v;
  const s = SHORTHANDS.get(k), l = lower(v);
  if (v.includes('(') && HAS_VAR.test(v)) { if (cssParts(v) === null || !wholeBlocks(v)) return null; return s ? s.parts.map((p) => [p, '', k, v]) : v; }
  if (s === undefined) return k === 'all' ? (WIDE.has(l) ? l : null) : k === 'font-family' ? (WIDE.has(l) ? l : familyWords(cssParts(v) ?? [])) : longhandValue(k, v);
  if (WIDE.has(l)) return s.parts.map((p) => [p, l]);
  if (k === 'font' && /^(?:caption|icon|menu|message-box|small-caption|status-bar|-apple-system[\w-]*)$/.test(l)) return s.parts.map((p) => (/^font-variant-/.test(p) ? [p, '', k, l, 'normal'] : [p, '', k, l]));
  const parts = cssParts(v), got = parts && parts.length ? s.read(parts, v) : null;
  return got === null || got.includes(null) || got.includes(undefined) ? null : s.parts.map((p, i) => [p, got[i]]);
}

// ---- declarations: a Map from names to [value, important, shorthand it waits for (a value with var()), its text]

/** Reads declarations. `strict`: properties that nobody knows are left out. */
function readDeclarations(t, descriptors = false) {
  const map = new Map();
  let depth = 0, quote = '', start = 0;
  const add = (decl) => {
    if (decl.includes('/*')) decl = decl.replace(/\/\*.*?(?:\*\/|$)/gs, ' ');
    const i = decl.indexOf(':');
    if (i <= 0) return;
    const raw = decl.slice(0, i).trim(), k = cssNameOf(raw);
    let v = decl.slice(i + 1).trim(), important = false;
    const m = v.includes('!') ? /\s*!\s*important$/i.exec(v) : null;
    if (m) { important = true; v = v.slice(0, m.index); }
    if (v === '' && !k.startsWith('--')) return;
    if (!/^(?:-?[a-z_]|--|\\)/i.test(k) || /[\s(){}]/.test(k.replace(/\\./g, ''))) return;
    // (Of no element, a descriptor has no place in a tree to count: CSS Values 5, "tree counting".)
    if ((descriptors === true || descriptors === 'font-face') && /(?:^|[^\w-])sibling-(?:index|count)\(/i.test(v.replace(/"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'/g, '""'))) return;
    // (A keyframe takes no `!important` and of the animation properties only how it goes on and how it adds up: CSS Animations 1, 3.)
    if (descriptors === 'keyframe') { if (important || (/^animation(?:-|$)/.test(k) && k !== 'animation-timing-function' && k !== 'animation-composition')) return; } else if (descriptors === 'font-face' && FACE_DESCRIPTORS.has(k)) { const x = faceValue(k, v); if (x !== null) { map.delete(k); map.set(k, [x, false]); } return; } else if (descriptors === 'palette') { const x = WIDE.has(lower(v)) || important ? null : paletteValue(k, v); if (x !== null) { map.delete(k); map.set(k, [x, false]); } return; } else if (descriptors && (DESCRIPTORS.has(k) || !KNOWN_CSS.has(k))) { const x = anyValue(k, v); if (x !== null) { map.delete(k); map.set(k, [x, false]); } return; }
    declare(map, k, v, important, true);
  };
  for (let i = 0; i < t.length; i++) {
    const c = t[i];
    if (c === '\\') { i++; continue; }
    if (quote) { if (c === quote) quote = ''; } else if (c === '"' || c === "'") quote = c;
    else if (c === '/' && t[i + 1] === '*') { const e = t.indexOf('*/', i + 2); i = e < 0 ? t.length : e + 1; } else if (c === '(' || c === '{' || c === '[') depth++; else if (c === ')' || c === '}' || c === ']') depth--;
    else if (c === ';' && depth <= 0) { add(t.slice(start, i)); start = i + 1; depth = 0; }
  }
  add(t.slice(start));
  return map;
}
/** The name of a property as it is kept: an old name gives way to the new one. */
const cssNameOf = (n) => { if (n.startsWith('--')) return n; const l = lower(n); return ALIASES.get(l) ?? l; };
/** Sets a property; `last` = it goes to the end (as when a text is read). False = nothing changed. */
function declare(map, k, v, important, last = false) {
  const custom = k.startsWith('--');
  if (!custom && !KNOWN_CSS.has(k)) return false;
  const x = custom ? (v.includes('(') && HAS_VAR.test(v) && cssParts(v) === null ? null : v) : cssTaken(k, v);
  if (x === null) return false;
  if (!last && typeof x === 'string' && !map.has('all') && k !== 'all') {
    const old = map.get(k);
    if (old !== undefined) {
      if (old[0] === x && old[1] === important && old[2] === undefined) return false;
      if (map.size > 1 && !custom && hasFlow(k)) standsLast(map, k);
    }
    map.set(k, [x, important]);
    return true;
  }
  const put = (name, entry) => {
    const old = map.get(name);
    if (last) { if (old !== undefined) { if (old[1] && !important) return false; map.delete(name); } map.set(name, entry); return true; }
    if (old !== undefined && old[0] === entry[0] && old[1] === entry[1] && old[3] === entry[3]) return false;
    // After another one that names the same side in the other way, it has to stand last to count.
    if (old !== undefined && map.size > 1 && hasFlow(name)) standsLast(map, name);
    map.set(name, entry);
    return true;
  };
  if (k === 'all') {
    let changed = false;
    for (const [n, e] of [...map]) if (n !== 'all' && n !== 'direction' && n !== 'unicode-bidi' && !n.startsWith('--') && (important || !e[1])) { map.delete(n); changed = true; }
    return put(k, [x, important]) || changed;
  }
  if (typeof x === 'string') {
    const all = map.get('all');
    // What `all` says already does not have to be said again.
    if (all !== undefined && all[0] === x && all[1] === important && !custom && k !== 'direction' && k !== 'unicode-bidi') return map.delete(k);
    return put(k, [x, important]);
  }
  let changed = false;
  for (const p of x) changed = put(p[0], p.length > 4 ? [p[1], important, p[2], p[3], p[4]] : p.length > 2 ? [p[1], important, p[2], p[3]] : [p[1], important]) || changed;
  return changed;
}
const flowNames = new Map();
const hasFlow = (k) => { let f = flowNames.get(k); if (f === undefined) flowNames.set(k, f = flowKind(k) !== null); return f; };
function standsLast(map, name) {
  const kind = flowKind(name), flow = isFlow(name);
  let after = false;
  for (const n of map.keys()) if (n === name) after = true; else if (after && isFlow(n) !== flow && flowKind(n) === kind) { map.delete(name); return; }
}
/** The value of a property or a shorthand, '' = it cannot be said. */
function declaredValue(map, k) {
  const e = map.get(k);
  if (e !== undefined) return k === 'all' && [...map.keys()].some((n) => n !== 'all' && n !== 'direction' && n !== 'unicode-bidi' && !n.startsWith('--')) ? '' : e[0];
  const s = SHORTHANDS.get(k), all = map.get('all');
  const wide = all !== undefined && k !== 'direction' && k !== 'unicode-bidi' && !k.startsWith('--') ? all : undefined;
  if (s === undefined) return wide?.[0] ?? '';
  return shorthandText(k, s, s.parts.map((p) => map.get(p) ?? wide)) ?? '';
}
function shorthandText(k, s, list) {
  // (A part that a system font sets to a known value, `font: menu` for `font-variant-*`, is that value for other shorthands.)
  // (Only when another part is said apart: alone they still wait for the font, CSSOM.)
  if (list.some((e) => e?.[4] && e[2] !== k) && list.some((e) => e !== undefined && e[2] === undefined)) list = list.map((e) => (e?.[4] && e[2] !== k ? [e[4], e[1]] : e));
  const a = list[0];
  if (a === undefined || list.some((e) => e === undefined || e[1] !== a[1])) return null;
  if (a[2] !== undefined || list.some((e) => e[2] !== undefined)) return list.every((e) => e[2] === k && e[3] === a[3]) ? a[3] : null;
  if (WIDE.has(a[0]) || list.some((e) => WIDE.has(e[0]))) return list.every((e) => e[0] === a[0]) ? a[0] : null;
  return s.write(list.map((e) => e[0])) || null;
}
/** A longhand that says the same as another one in another direction of writing: the order between them counts. */
const flowKind = (k) => { const m = /^(margin|padding|border|inset|scroll-margin|scroll-padding|top|right|bottom|left)(?:-|$)/.exec(k); return m === null || /radius|image/.test(k) ? null : /^(?:top|right|bottom|left)$/.test(m[1]) ? 'inset' : m[1] + (m[1] === 'border' ? k.slice(k.lastIndexOf('-')) : ''); };
const isFlow = (k) => /-(?:block|inline)-/.test(`${k}-`);
function declarationText(map) {
  let out = '', simple = true;
  const many = map.size > 1;
  // Without parts of shorthands there is nothing to put together.
  map.forEach((e, k) => { if (e[2] !== undefined || (many && IN_SHORT.has(k))) simple = false; else out += `${out === '' ? '' : ' '}${k}:${e[0] === '' ? '' : ' '}${e[0]}${e[1] ? ' !important' : ''};`; });
  if (simple) return out;
  out = '';
  const said = new Set(), say = (k, v, important) => { out += `${out === '' ? '' : ' '}${k}:${v === '' ? '' : ' '}${v}${important ? ' !important' : ''};`; };
  let groups = null, keys = null;
  for (const [k, e] of map) if (e[2] !== undefined) (groups ??= new Map()).set(e[2] + e[3], e);
  for (const [k, e] of map) {
    if (said.has(k)) continue;
    // A shorthand with var() is said before whatever changes a part of it.
    if (groups !== null) for (const [id, g] of groups) if (SHORTHANDS.get(g[2]).parts.includes(k) && (e === g || e[2] !== g[2])) { say(g[2], g[3], g[1]); groups.delete(id); }
    if (e[2] !== undefined) { if (groups?.has(e[2] + e[3])) { say(e[2], e[3], e[1]); groups.delete(e[2] + e[3]); } continue; }
    let done = false;
    const names = IN_SHORT.get(k);
    if (names !== undefined && map.size > 1) for (const n of names) {
      const s = SHORTHANDS.get(n);
      if (!s.parts.every((p) => map.has(p) && !said.has(p))) continue;
      const v = shorthandText(n, s, s.parts.map((p) => map.get(p)));
      if (v === null) continue;
      // Nothing of the same kind, in the other way of naming the sides, may stand between its parts.
      const kind = flowKind(k);
      if (kind !== null) {
        keys ??= [...map.keys()];
        const at = s.parts.map((p) => keys.indexOf(p)), a = Math.min(...at), b = Math.max(...at), flow = isFlow(k);
        if (keys.slice(a, b).some((x) => !s.parts.includes(x) && isFlow(x) !== flow && flowKind(x) === kind)) continue;
      }
      say(n, v, e[1]);
      for (const p of s.parts) said.add(p);
      done = true;
      break;
    }
    if (!done) say(k, e[0], e[1]);
  }
  return out;
}
/** Takes a property out; false = it was not there. */
function undeclare(map, k) {
  if (k === 'all') { let any = false; for (const n of [...map.keys()]) if (n !== 'direction' && n !== 'unicode-bidi' && !n.startsWith('--')) any = map.delete(n) || any; return any; }
  const s = SHORTHANDS.get(k);
  if (s === undefined) return map.delete(k);
  let any = false;
  for (const p of s.parts) any = map.delete(p) || any;
  return any;
}

// ---- conditions: CSS.supports(text), @supports

/** Is this a property with a value that it takes? */
const supportsValue = (k, v) => { const n = cssNameOf(k.trim()), t = v.trim(); return n.startsWith('--') ? n.length > 2 && cssParts(t) !== null : KNOWN_CSS.has(n) && t !== '' && !/!/.test(t.replace(/\\[\s\S]/g, '')) && cssTaken(n, t) !== null; };
/** A condition of @supports; null = not one. */
/** The rules `@…` that we know (`at-rule()`, CSS Conditional 5, 8.1); `@charset` is no rule. */
const KNOWN_AT_RULES = new Set('import namespace media supports font-face keyframes page counter-style font-feature-values font-palette-values property layer container scope starting-style view-transition position-try swash annotation ornaments stylistic styleset character-variant historical-forms top-left-corner top-left top-center top-right top-right-corner bottom-left-corner bottom-left bottom-center bottom-right bottom-right-corner left-top left-middle left-bottom right-top right-middle right-bottom'.split(' '));
function supportsText(t) {
  let i = 0;
  const space = () => { while (/\s/.test(t[i] ?? '')) i++; };
  const word = (w) => { if (lower(t.slice(i, i + w.length)) === w && /[\s(]/.test(t[i + w.length] ?? '')) { i += w.length; space(); return true; } return false; };
  const closed = () => { let d = 0, q = ''; for (let j = i; j < t.length; j++) { const c = t[j]; if (c === '\\') { j++; continue; } if (q) { if (c === q) q = ''; } else if (c === '"' || c === "'") q = c; else if (c === '(') d++; else if (c === ')' && --d === 0) return j; } return -1; };
  const one = () => {
    const f = /^([\w-]+)\(/.exec(t.slice(i)), e = closed();
    if (e < 0 || (f === null && t[i] !== '(')) return null;
    const inside = t.slice(i + (f ? f[0].length : 1), e);
    i = e + 1; space();
    if (f !== null) { const n = lower(f[1]); return n === 'selector' ? hFull('selector', inside, false, true) !== null : n === 'font-tech' || n === 'font-format' ? /^\s*(?:woff2?|truetype|opentype|features-opentype|variations|color-colrv0)\s*$/i.test(inside) : n === 'at-rule' ? KNOWN_AT_RULES.has(lower(/^\s*@([\w-]+)\s*$/.exec(inside)?.[1] ?? '')) : false; }
    const m = /^\s*(-?-?[\w-]+)\s*:(.*)$/s.exec(inside);
    if (m !== null) return supportsValue(m[1], m[2].replace(/!\s*important\s*$/i, ''));
    const deep = supportsText(inside);
    return deep ?? false;
  };
  space();
  if (word('not')) { const a = one(); return a === null || i < t.length ? null : !a; }
  let v = one(), op = '';
  if (v === null) return null;
  while (i < t.length) {
    const w = word('and') ? 'and' : word('or') ? 'or' : '';
    if (w === '' || (op !== '' && op !== w)) return null;
    op = w;
    const b = one();
    if (b === null) return null;
    v = w === 'and' ? v && b : v || b;
  }
  return v;
}
