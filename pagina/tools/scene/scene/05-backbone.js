// The older way: Backbone, Underscore templates and jQuery, with its router and its server calls.
import $ from 'jquery'; import _ from 'underscore'; import Backbone from 'backbone';
import { log, click, type, key, tree, until, wait, root, text } from 'proba';
export default async () => {
  Backbone.$ = $;
  const Item = Backbone.Model.extend({ defaults: { nume: '', gata: false }, validate: (a) => (a.nume ? undefined : 'gol') });
  const List = Backbone.Collection.extend({ model: Item, url: '/produse.json', parse: (r) => r.produse, comparator: 'nume' });
  const Row = Backbone.View.extend({ tagName: 'li', template: _.template('<label><input type="checkbox" <%= gata ? "checked" : "" %>> <%- nume %></label> <% if (gata) { %><s>gata</s><% } %><button class="x">×</button>'),
    events: { 'change input': 'toggle', 'click .x': 'clear', 'dblclick label': 'edit' }, initialize() { this.listenTo(this.model, 'change', this.render); this.listenTo(this.model, 'destroy remove', this.remove); },
    render() { this.$el.html(this.template(this.model.toJSON())).toggleClass('gata', this.model.get('gata')); return this; }, toggle() { this.model.set('gata', !this.model.get('gata')); }, clear() { this.model.collection.remove(this.model); }, edit() { log('editare', this.model.get('nume')); } });
  const list = new List();
  const App = Backbone.View.extend({ el: root, events: { 'keypress .nou': 'add', submit: (e) => e.preventDefault() }, initialize() { this.$el.html('<form><input class="nou"></form><ul></ul><p></p>'); this.listenTo(list, 'reset sync sort', this.all); this.listenTo(list, 'all', (n) => { log('ev', n); this.$('p').text(`${list.where({ gata: true }).length}/${list.length}`); }); this.listenTo(list, 'invalid', (m, e) => log('greșit', e)); },
    all() { this.$('ul').empty().append(list.map((m) => new Row({ model: m }).render().el)); }, add(e) { if (e.which !== 13) return; list.add({ nume: $(e.target).val() }, { validate: true }); list.sort(); $(e.target).val(''); } });
  new App(); await list.fetch(); await wait(); log(text('ul'));
  await type('.nou', 'Covor <b>'); await key('Enter'); await key('Enter'); log(tree('ul'));
  await click('li:nth-child(2) input'); await click('li:nth-child(1) .x'); log(text(root), root.querySelectorAll('.gata').length);
  const R = Backbone.Router.extend({ routes: { '': 'acasa', 'p/:id(/:tab)': 'p', '*rest': 'altul' }, acasa: () => log('acasă'), p: (id, tab, q) => log('p', id, tab, q), altul: (r) => log('altul', r) });
  const r = new R(); Backbone.history.start(); r.navigate('p/5/poze?x=1', { trigger: true }); location.hash = '#nimic/aici'; await wait(100); history.back(); await wait(100); log(location.hash);
  root.insertAdjacentHTML('beforeend', '<div id="a" style="width:100px;height:50px;background:red">x</div>');
  $('#a').on('click.ns', { z: 1 }, (e, x) => log('clic', e.data, x, e.namespace)).trigger('click.ns', ['în plus']).off('.ns').trigger('click');
  await $('#a').animate({ width: 40, opacity: 0.5 }, 120).fadeOut(80).promise(); log(tree('#a'), $('#a').is(':visible'), $('<div><p class="a"/><p class="b"/></div>').find('p:not(.a):first').attr('class'), $.param({ a: [1, 2], b: { c: 'ț' } }), $('form').serialize());
  await $.ajax('/nuexista').catch((x, s, e) => log('ajax', x.status, s, e)); $('#a').load('/randuri.html .rand b', function () { log('încărcat', this.innerHTML); }); await wait(200);
};
