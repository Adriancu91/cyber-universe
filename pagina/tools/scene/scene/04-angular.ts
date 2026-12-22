// Angular, built in the page itself: signals, forms with rules, the router, pipes.
import 'zone.js';
import '@angular/compiler';
import { Component, signal, computed, effect, inject, Injectable, Input, Output, EventEmitter, Directive, HostListener, HostBinding, Pipe, LOCALE_ID, ChangeDetectionStrategy, provideZoneChangeDetection } from '@angular/core';
import { bootstrapApplication } from '@angular/platform-browser';
import { CommonModule, registerLocaleData } from '@angular/common';
import ro from '@angular/common/locales/ro';
import { ReactiveFormsModule, FormsModule, FormBuilder, Validators } from '@angular/forms';
import { provideRouter, RouterOutlet, RouterLink, RouterLinkActive, ActivatedRoute, Router } from '@angular/router';
import { Subject, debounceTime, map, distinctUntilChanged, scan, switchMap, of, delay } from 'rxjs';
import { log, click, type, tree, wait, until, root, text } from 'proba';
registerLocaleData(ro);
class Cos { items = signal<number[]>([]); total = computed(() => this.items().reduce((a, b) => a + b, 0)); add(x: number) { this.items.update((l) => [...l, x]); } }
(Injectable({ providedIn: 'root' }) as any)(Cos);
class Scurt { transform(v: string, n = 5) { return v.length > n ? v.slice(0, n) + '…' : v; } }
(Pipe({ name: 'scurt', standalone: true }) as any)(Scurt);
class Lista { cos = inject(Cos); fb = inject(FormBuilder); cauta = new Subject<string>(); gasite: string[] = [];
  f = this.fb.group({ nume: ['', [Validators.required, Validators.minLength(3)]], email: ['', Validators.email], varsta: [18, Validators.min(18)], acord: [false, Validators.requiredTrue] });
  constructor() { this.cauta.pipe(map((x) => x.trim()), distinctUntilChanged(), debounceTime(40), switchMap((x) => of(['unu', 'doi', 'trei'].filter((y) => y.includes(x))).pipe(delay(20)))).subscribe((l) => { this.gasite = l; log('găsite', l); }); effect(() => log('total', this.cos.total())); }
  trimite() { log('formular', this.f.valid, this.f.value, Object.keys(this.f.controls).filter((k) => (this.f.controls as any)[k].invalid)); } }
(Component({ selector: 'app-lista', standalone: true, imports: [CommonModule, ReactiveFormsModule, RouterLink, Scurt], template: `
  <form [formGroup]="f" (ngSubmit)="trimite()"><input formControlName="nume"><small *ngIf="f.controls.nume.invalid && f.controls.nume.touched">prea scurt</small><input formControlName="email"><input type="number" formControlName="varsta"><input type="checkbox" formControlName="acord"><button>Trimite</button></form>
  <input class="cauta" (input)="cauta.next($any($event.target).value)"><ul>@for (g of gasite; track g; let i = $index) {<li [class.par]="i % 2 === 0">{{ g | uppercase }}</li>} @empty {<li>nimic</li>}</ul>
  <button class="add" (click)="cos.add(1234.5)">+</button><p>{{ cos.total() | currency:'RON':'symbol':'1.2-2' }} {{ 1765700000000 | date:'fullDate':'UTC' }} {{ 'cuvântlung' | scurt:4 }} {{ {a: 1} | json }}</p>
  <a routerLink="/detaliu/7" [queryParams]="{x: 1}">detaliu</a>@switch (cos.items().length) { @case (0) {<i>gol</i>} @case (1) {<i>unul</i>} @default {<i>multe</i>} }` }) as any)(Lista);
class Detaliu { r = inject(ActivatedRoute); id = this.r.snapshot.paramMap.get('id'); x = this.r.snapshot.queryParamMap.get('x'); cos = inject(Cos); text = 'abc'; }
(Component({ selector: 'app-detaliu', standalone: true, imports: [RouterLink, FormsModule], template: `<h2>Detaliu {{ id }} {{ x }} {{ cos.total() }}</h2><textarea [(ngModel)]="text"></textarea><b [style.color]="text.length > 4 ? 'red' : null">{{ text }}</b><a routerLink="/">înapoi</a> @defer (on timer(30ms)) {<s>târziu</s>} @placeholder {<s>loc</s>}` }) as any)(Detaliu);
class App { r = inject(Router); constructor() { this.r.events.subscribe((e: any) => { if (/NavigationEnd|NavigationCancel/.test(e.toString())) log(e.toString()); }); } }
(Component({ selector: 'app-root', standalone: true, imports: [RouterOutlet, RouterLink, RouterLinkActive], template: `<nav><a routerLink="/" routerLinkActive="activ" [routerLinkActiveOptions]="{exact: true}">lista</a></nav><router-outlet/>` }) as any)(App);
export default async () => {
  root.innerHTML = '<app-root></app-root>';
  document.head.insertAdjacentHTML('beforeend', '<base href="/">');
  await bootstrapApplication(App, { providers: [provideZoneChangeDetection({ eventCoalescing: false }), { provide: LOCALE_ID, useValue: 'ro' }, provideRouter([{ path: '', component: Lista }, { path: 'detaliu/:id', component: Detaliu, canActivate: [() => wait(20).then(() => true)] }])] });
  await until(() => root.querySelector('form')); log(text(root));
  await type('form input', 'Io'); await click('form button'); log(text('form')); await type('form input', 'n'); await click('[type=checkbox]'); await click('form button');
  await type('.cauta', 'i'); await wait(150); await type('.cauta', ' '); await wait(150); await click('.add'); await click('.add'); log(text(root));
  await click('app-lista a'); await until(() => root.querySelector('h2')); log(location.pathname + location.search); await type('textarea', 'de'); await wait(100); log(tree(root));
  history.back(); await until(() => root.querySelector('form')); log(location.pathname, text('i')); log(tree('app-lista'));
};
