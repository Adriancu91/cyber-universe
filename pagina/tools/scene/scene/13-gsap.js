// GSAP with ScrollTrigger, AOS and lazysizes: pages that move while they are scrolled.
import gsap from 'gsap'; import { ScrollTrigger } from 'gsap/ScrollTrigger'; import { ScrollToPlugin } from 'gsap/ScrollToPlugin'; import AOS from 'aos'; import 'aos/dist/aos.css'; import 'lazysizes';
import { log, click, tree, wait, until, root, text } from 'proba';
const num = (s) => s.replace(/-?\d+\.\d+/g, (x) => String(Math.round(x * 10) / 10));
export default async () => {
  gsap.registerPlugin(ScrollTrigger, ScrollToPlugin);
  root.innerHTML = '<div id="a" style="width:100px;height:20px">a</div><div style="height:1500px">sus</div><div id="b" data-aos="fade-up" style="height:200px">b</div><img class="lazyload" data-src="data:image/gif;base64,R0lGODlhAQABAAAAACH5BAEKAAEALAAAAAABAAEAAAICTAEAOw==" width="50" height="50"><div id="c" style="height:300px"><p>1</p><p>2</p><p>3</p></div><div style="height:1500px">jos</div>';
  AOS.init({ duration: 50, once: false }); const o = { n: 0 };
  await new Promise((r) => { gsap.timeline({ onComplete: r, defaults: { ease: 'power2.inOut' } }).to('#a', { x: 100, rotation: 90, duration: 0.1 }).to(o, { n: 1000, duration: 0.1, snap: 'n' }, '<').fromTo('#a', { opacity: 0 }, { opacity: 1, backgroundColor: '#f00', duration: 0.05 }, '+=0.02').add(() => log('etichetă'), 'x').set('#a', { clearProps: 'opacity' }); });
  log(num(document.querySelector('#a').getAttribute('style')), o.n); const t = gsap.to('#a', { x: 200, paused: true, duration: 1, ease: 'none' }); t.progress(0.25); log(num(document.querySelector('#a').style.transform), gsap.getProperty('#a', 'x'), gsap.utils.wrap([1, 2, 3], 4), gsap.utils.mapRange(0, 10, 0, 100, 3), gsap.parseEase('back.out(1.7)')(0.5).toFixed(4));
  ScrollTrigger.create({ trigger: '#b', start: 'top center', end: 'bottom top', toggleClass: 'activ', onToggle: (s) => log('trece', s.isActive, s.direction) });
  gsap.from('#c p', { y: 50, opacity: 0, stagger: 0.02, duration: 0.05, scrollTrigger: { trigger: '#c', start: 'top bottom', toggleActions: 'play none none reset' }, onComplete: () => log('rândurile au venit') }); gsap.to('#a', { scrollTrigger: { trigger: '#c', scrub: true, start: 'top bottom', end: 'top top', onUpdate: (s) => { last = s.progress; } }, width: 300, ease: 'none' }); let last = 0;
  await wait(100); window.scrollTo(0, 1400); await wait(400); log(document.querySelector('#b').className, document.querySelector('img').className); window.scrollTo(0, 5000); await wait(400); log(document.querySelector('#b').className, last, document.querySelector('#a').style.width); await new Promise((r) => gsap.to(window, { scrollTo: 0, duration: 0.1, onComplete: r })); await wait(300); log(window.scrollY, last, document.querySelector('#b').className); log(num(tree('#c', { numbers: true })));
  log(ScrollTrigger.getAll().map((s) => [s.start, s.end])); ScrollTrigger.getAll().forEach((s) => s.kill()); gsap.globalTimeline.clear();
};
