// Vue 3 written by the server, with Pinia, vue-i18n, teleports, transitions and kept pages.
import { createSSRApp, h, ref, computed, watch, nextTick, Teleport, Transition, TransitionGroup, KeepAlive, defineComponent, onMounted, onActivated, onDeactivated, withDirectives, vModelText, vShow, Suspense, defineAsyncComponent, provide, inject } from 'vue';
import { renderToString } from '@vue/server-renderer';
import { createPinia, defineStore } from 'pinia';
import { createI18n, useI18n } from 'vue-i18n';
import { log, click, type, tree, wait, until, root, text } from 'proba';
const useCart = defineStore('cos', () => { const items = ref([]); const total = computed(() => items.value.reduce((s, x) => s + x.pret, 0)); return { items, total, add: (x) => items.value.push(x) }; });
const Page = (name) => defineComponent({ name, setup() { const n = ref(0); onActivated(() => log('vie', name)); onDeactivated(() => log('oprită', name)); return () => h('button', { class: 'pagina', onClick: () => n.value++ }, `${name} ${n.value}`); } });
const A = Page('A'), B = Page('B'), Late = defineAsyncComponent(() => Promise.resolve(defineComponent({ setup: () => () => h('b', `târziu ${inject('cheie')}`) })));
const App = defineComponent({ setup() {
  const cart = useCart(), { t, locale, n, d } = useI18n(), word = ref(''), page = ref('A'), open = ref(false), rows = ref([1, 2, 3]);
  provide('cheie', 'K'); onMounted(() => log('montat')); watch(word, (a, b) => log('cuvânt', b, a));
  return () => h('div', { id: 'app' }, [
    h('h1', t('salut', { nume: word.value || '…' })), h('p', { class: 'suma' }, n(cart.total, 'bani')), h('p', { class: 'plural' }, t('produse', cart.items.length)), h('time', d(new Date(Date.UTC(2026, 11, 19)), 'lung')),
    withDirectives(h('input', { 'onUpdate:modelValue': (v) => { word.value = v; } }), [[vModelText, word.value, undefined, { trim: true }]]),
    h('button', { class: 'cos', onClick: () => cart.add({ pret: 1234.5 }) }, '+'), h('button', { class: 'limba', onClick: () => { locale.value = locale.value === 'ro' ? 'en' : 'ro'; } }, locale.value),
    h('button', { class: 'comuta', onClick: () => { page.value = page.value === 'A' ? 'B' : 'A'; } }, 'comută'), h(KeepAlive, null, () => h(page.value === 'A' ? A : B)),
    h('button', { class: 'deschide', onClick: () => { open.value = !open.value; } }, 'deschide'), h(Teleport, { to: 'body' }, h(Transition, { name: 'f', onAfterEnter: () => log('a intrat'), onAfterLeave: () => log('a ieșit') }, () => (open.value ? h('div', { class: 'fereastra' }, 'fereastră') : null))),
    withDirectives(h('i', 'ascuns'), [[vShow, open.value]]), h('button', { class: 'amesteca', onClick: () => { rows.value = [3, 4, 1]; } }, 'amestecă'),
    h(TransitionGroup, { tag: 'ul', name: 'l' }, () => rows.value.map((r) => h('li', { key: r }, r))), h(Suspense, null, { default: () => h(Late), fallback: () => 'aștept' }),
  ]);
} });
const make = () => createSSRApp(App).use(createPinia()).use(createI18n({ legacy: false, locale: 'ro', messages: { ro: { salut: 'Bună, {nume}!', produse: 'niciun produs | un produs | {n} produse' }, en: { salut: 'Hello {nume}!', produse: 'nothing | one thing | {n} things' } },
  numberFormats: { ro: { bani: { style: 'currency', currency: 'RON' } }, en: { bani: { style: 'currency', currency: 'USD' } } }, datetimeFormats: { ro: { lung: { dateStyle: 'full', timeZone: 'UTC' } }, en: { lung: { dateStyle: 'full', timeZone: 'UTC' } } } }));
export default async () => {
  document.head.insertAdjacentHTML('beforeend', '<style>.f-enter-active,.f-leave-active{transition:opacity .08s}.f-enter-from,.f-leave-to{opacity:0}.l-move{transition:transform .08s}</style>');
  root.innerHTML = await renderToString(make()); log(tree(root)); const kept = root.querySelector('input');
  make().mount(root); await wait(); log(kept === root.querySelector('input'));
  await type('input', ' Ion '); await click('.cos'); await click('.cos'); log(text('#app')); await click('.limba'); log(text('#app'));
  await click('.pagina'); await click('.comuta'); await click('.comuta'); log(text('.pagina'));
  await click('.deschide'); await wait(200); log(tree('.fereastra')); await click('.deschide'); await until(() => !document.querySelector('.fereastra')); await click('.amesteca'); await wait(250); log(tree(root));
};
