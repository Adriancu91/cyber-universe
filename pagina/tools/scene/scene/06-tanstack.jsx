// The TanStack family: questions to the server kept and refreshed, a table with sorting and pages, a long list drawn only where it is seen, forms.
import { createRoot } from 'react-dom/client'; import { useRef, useState } from 'react';
import { QueryClient, QueryClientProvider, useQuery, useMutation, useInfiniteQuery, useQueryClient, useIsFetching } from '@tanstack/react-query';
import { useVirtualizer } from '@tanstack/react-virtual'; import { useForm } from '@tanstack/react-form';
import * as T from '@tanstack/react-table';
import { log, click, type, tree, wait, until, root, text } from 'proba';
const Rows = () => {
  const c = useQueryClient(), q = useQuery({ queryKey: ['p'], queryFn: async ({ signal }) => (await fetch('/produse.json', { signal })).json(), select: (d) => d.produse, staleTime: 1e6 }), bad = useQuery({ queryKey: ['rea'], retry: 1, retryDelay: 20, queryFn: async () => { const r = await fetch('/lipsa.json'); if (!r.ok) throw new Error(`stare ${r.status}`); } });
  const m = useMutation({ mutationFn: async (x) => { await wait(40); return x; }, onMutate: (x) => { const was = c.getQueryData(['p']); c.setQueryData(['p'], (d) => ({ produse: [...d.produse, { id: 9, nume: x, pret: 1 }] })); return was; }, onSettled: (d, e, v) => log('gata', d, e, v) });
  return <div id="q">{q.status} {q.data?.map((x) => x.nume).join()} | {bad.status} {bad.error?.message} | {useIsFetching()} <button id="m" onClick={() => m.mutate('Ușă')}>{m.status}</button></div>;
};
const More = () => { const q = useInfiniteQuery({ queryKey: ['inf'], initialPageParam: 0, queryFn: async ({ pageParam }) => { await wait(20); return { l: [pageParam, pageParam + 1], next: pageParam < 4 ? pageParam + 2 : undefined }; }, getNextPageParam: (p) => p.next }); return <button id="inf" disabled={!q.hasNextPage} onClick={() => q.fetchNextPage()}>{q.data?.pages.flatMap((p) => p.l).join()}</button>; };
const data = Array.from({ length: 23 }, (_, i) => ({ nume: `n${(i * 7) % 23}`, pret: (i * 13) % 17, fel: i % 3 ? 'a' : 'b' })), h = T.createColumnHelper?.();
const Table = () => {
  if (!T.useReactTable) return <p>{Object.keys(T).filter((k) => /^use|create.*Table/.test(k)).join()}</p>;
  const [sorting, setSorting] = useState([]), [globalFilter, setFilter] = useState('');
  const t = T.useReactTable({ data, columns: [h.accessor('nume', { header: 'Nume', cell: (i) => <b>{i.getValue()}</b> }), h.accessor('pret', { header: 'Preț', aggregationFn: 'sum' }), h.accessor('fel', { header: 'Fel' })], state: { sorting, globalFilter }, onSortingChange: setSorting, onGlobalFilterChange: setFilter, initialState: { pagination: { pageSize: 4 } }, getCoreRowModel: T.getCoreRowModel(), getSortedRowModel: T.getSortedRowModel(), getFilteredRowModel: T.getFilteredRowModel(), getPaginationRowModel: T.getPaginationRowModel() });
  return <div id="t"><input value={globalFilter} onChange={(e) => setFilter(e.target.value)} /><table><thead>{t.getHeaderGroups().map((g) => <tr key={g.id}>{g.headers.map((x) => <th key={x.id} onClick={x.column.getToggleSortingHandler()}>{T.flexRender(x.column.columnDef.header, x.getContext())}{{ asc: '↑', desc: '↓' }[x.column.getIsSorted()]}</th>)}</tr>)}</thead><tbody>{t.getRowModel().rows.map((r) => <tr key={r.id}>{r.getVisibleCells().map((c) => <td key={c.id}>{T.flexRender(c.column.columnDef.cell, c.getContext())}</td>)}</tr>)}</tbody></table><button id="next" onClick={() => t.nextPage()}>{t.getState().pagination.pageIndex + 1}/{t.getPageCount()}</button></div>;
};
const Long = () => { const r = useRef(null), v = useVirtualizer({ count: 1000, getScrollElement: () => r.current, estimateSize: () => 20, overscan: 2 }); return <div id="v" ref={r} style={{ height: 100, overflow: 'auto' }}><div style={{ height: v.getTotalSize(), position: 'relative' }}>{v.getVirtualItems().map((i) => <div key={i.key} style={{ position: 'absolute', top: 0, height: 20, transform: `translateY(${i.start}px)` }}>{i.index}</div>)}</div></div>; };
const Form = () => { const f = useForm({ defaultValues: { nume: '', copii: [{ v: 1 }] }, onSubmit: ({ value }) => log('trimis', value) }); return <form id="f" onSubmit={(e) => { e.preventDefault(); f.handleSubmit(); }}><f.Field name="nume" validators={{ onChange: ({ value }) => (value.length < 2 ? 'scurt' : undefined), onChangeAsyncDebounceMs: 30, onChangeAsync: async ({ value }) => { await wait(10); return value === 'rau' && 'ocupat'; } }} children={(x) => <><input name="nume" value={x.state.value} onBlur={x.handleBlur} onChange={(e) => x.handleChange(e.target.value)} /><em>{x.state.meta.errors.join()}</em></>} /><f.Subscribe selector={(s) => [s.canSubmit, s.isDirty]} children={([a, b]) => <button disabled={!a}>{String(b)}</button>} /></form>; };
export default async () => {
  createRoot(root).render(<QueryClientProvider client={new QueryClient()}><Rows /><More /><Table /><Long /><Form /></QueryClientProvider>);
  await until(() => /error/.test(text('#q'))); log(text('#q')); await click('#m'); await wait(120); log(text('#q'));
  await click('#inf'); await until(() => /2,3/.test(text('#inf'))); await click('#inf'); await until(() => document.querySelector('#inf').disabled); log(text('#inf'));
  log(tree('#t')); await click('#t th'); await click('#t th'); await click('#next'); log(text('#t')); await type('#t input', 'n2'); log(text('#t'));
  log(text('#v')); document.querySelector('#v').scrollTop = 5000; await wait(250); log(text('#v'));
  await type('#f input', 'r'); log(text('#f')); await type('#f input', 'au'); await wait(120); log(text('#f')); await type('#f input', 'l'); await wait(120); await click('#f button'); log(text('#f'));
};
