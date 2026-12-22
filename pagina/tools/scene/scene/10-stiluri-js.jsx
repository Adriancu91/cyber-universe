// Styles written by scripts: styled-components and Emotion (the rules, not only the classes).
import { createRoot } from 'react-dom/client'; import { useState } from 'react'; import styled, { ThemeProvider, createGlobalStyle, keyframes, css } from 'styled-components'; import est from '@emotion/styled'; import { css as ecss, Global, keyframes as ek, ClassNames } from '@emotion/react'; import { jsx } from '@emotion/react';
import { log, click, tree, wait, root, text } from 'proba';
const turn = keyframes`from { transform: rotate(0) } to { transform: rotate(360deg) }`, G = createGlobalStyle`body { margin: 0; color: ${(p) => p.theme.text}; }`;
const B = styled.button.attrs((p) => ({ type: 'button', 'data-m': p.$mare ? 'da' : 'nu' }))`color: ${(p) => p.theme.main}; padding: ${(p) => (p.$mare ? '10px 20px' : '2px')}; &:hover { color: red; } ${(p) => p.$mare && css`font-weight: bold; animation: ${turn} 1s linear infinite;`} @media (min-width: 500px) { border: 1px solid blue; } > span { opacity: .5; }`;
const C = styled(B)`background: yellow; ${B}:focus & { outline: none; }`, E = est('p', { shouldForwardProp: (k) => k !== 'tare' })`letter-spacing: 1px; font-size: ${(p) => (p.tare ? 20 : 10)}px; &::after { content: "ș"; } `;
const App = () => { const [dark, set] = useState(false); return <ThemeProvider theme={dark ? { main: 'rgb(1, 2, 3)', text: 'white' } : { main: 'green', text: 'black' }}><G /><Global styles={ecss`.global { display: none }`} /><B onClick={() => set(!dark)}>mic</B><B $mare><span>mare</span></B><C as="a" href="#">legătură</C><E tare={dark}>emoție</E>{jsx('i', { css: { color: 'purple', ':first-of-type': { marginLeft: 3 }, '@media print': { display: 'none' } } }, 'i')}<b className="global">g</b><ClassNames>{({ css, cx }) => <u className={cx('x', css({ zIndex: 3 }))}>u</u>}</ClassNames></ThemeProvider>; };
const style = (x, ...k) => { const s = getComputedStyle(root.querySelector(x)); return k.map((q) => `${q}=${s[q]}`).join(' '); };
const rules = () => { return [...document.styleSheets].slice(1).flatMap((s) => [...s.cssRules].map((r) => r.cssText.replace(' 0s infinite normal none running', ' infinite'))); };
export default async () => {
  createRoot(root).render(<App />); await wait(120); log(tree(root)); log(rules().join('\n'));
  log(style('button', 'color', 'padding', 'borderTopWidth'), style('[data-m=da]', 'fontWeight', 'animationDuration', 'animationIterationCount'), style('a', 'backgroundColor', 'color'), style('p', 'fontSize', 'letterSpacing'), style('i', 'color', 'marginLeft'), style('.global', 'display'), getComputedStyle(document.body).color);
  await click('button'); await wait(); log(style('button', 'color'), style('p', 'fontSize'), getComputedStyle(document.body).color); log(tree(root)); log(rules().length);
};
