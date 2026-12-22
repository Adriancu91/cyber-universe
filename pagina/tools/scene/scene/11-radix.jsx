// Radix: windows, menus, lists and tabs from which many React sites are made (shadcn/ui).
import { createRoot } from 'react-dom/client'; import * as D from '@radix-ui/react-dialog'; import * as M from '@radix-ui/react-dropdown-menu'; import * as S from '@radix-ui/react-select'; import * as T from '@radix-ui/react-tabs';
import { log, click, key, type, hover, tree, wait, until, root, text } from 'proba';
const App = () => <><D.Root onOpenChange={(o) => log('dialog', o)}><D.Trigger id="d">deschide</D.Trigger><D.Portal><D.Overlay className="o" /><D.Content><D.Title>Titlu</D.Title><D.Description>descriere</D.Description><input id="in" /><D.Close>închide</D.Close></D.Content></D.Portal></D.Root>
  <M.Root onOpenChange={(o) => log('meniu', o)}><M.Trigger id="m">meniu</M.Trigger><M.Portal><M.Content><M.Item onSelect={() => log('copiat')}>Copiază</M.Item><M.Item disabled>Oprit</M.Item><M.CheckboxItem checked onCheckedChange={(c) => log('bifă', c)}>Arată</M.CheckboxItem><M.Sub><M.SubTrigger>Mai mult</M.SubTrigger><M.Portal><M.SubContent><M.Item onSelect={() => log('adânc')}>Adânc</M.Item></M.SubContent></M.Portal></M.Sub></M.Content></M.Portal></M.Root>
  <S.Root defaultValue="b" name="fruct" onValueChange={(v) => log('ales', v)}><S.Trigger id="s"><S.Value /></S.Trigger><S.Portal><S.Content position="popper"><S.Viewport>{['a', 'b', 'c'].map((x) => <S.Item key={x} value={x}><S.ItemText>fruct {x}</S.ItemText></S.Item>)}</S.Viewport></S.Content></S.Portal></S.Root>
  <T.Root defaultValue="1"><T.List><T.Trigger value="1">unu</T.Trigger><T.Trigger value="2">doi</T.Trigger><T.Trigger value="3" disabled>trei</T.Trigger></T.List><T.Content value="1">conținut 1</T.Content><T.Content value="2">conținut 2</T.Content></T.Root></>;
const who = () => { const a = document.activeElement; return `${a.localName}#${a.id.replace(/radix-.*/, '')} ${a.getAttribute('role') ?? ''} ${a.textContent.slice(0, 20)}`; };
const all = () => tree(document.body, { skip: (n) => n.id === 'nimic' }).replace(/ data-radix-(popper|collection)[^=]*="[^"]*"/g, '').replace(/ data-(side|align)="[^"]*"/g, '');
export default async () => {
  createRoot(root).render(<App />); await wait(); log(all());
  await click('#d'); log(who()); log(all()); await key('Tab'); log(who()); await key('Tab'); log(who()); await type('#in', 'x'); await key('Escape'); await wait(); log(who(), document.body.getAttribute('style'));
  await click('#m'); log(who()); await key('ArrowDown'); log(who()); await key('ArrowDown'); log(who()); await key('m'); log(who()); await key('ArrowRight'); await wait(150); log(who()); log(all()); await key('Enter'); await wait(150); log(who());
  await click('#m'); await key('ArrowDown', 'Enter'); await wait(100); await click('#m'); await click('[role=menuitemcheckbox]'); await wait(100);
  document.querySelector('#s').focus(); await key('Enter'); await wait(100); log(who()); await key('ArrowDown'); log(who()); await key('Enter'); await wait(100); log(text('#s'), document.querySelector('select')?.value, who());
  await click('[role=tab]'); await key('ArrowRight'); log(who(), text('[role=tabpanel]:not([hidden])')); await key('ArrowRight'); log(who()); log(all());
};
