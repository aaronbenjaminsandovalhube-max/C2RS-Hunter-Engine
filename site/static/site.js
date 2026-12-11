/* C2RS Hunter Engine — Zola site JS: tabs, directory search/filter, copy TOML */
(function () {
  'use strict';

  /* ---------- recipe detail: tabs ---------- */
  var tabs = document.querySelectorAll('.tab');
  tabs.forEach(function (t) {
    t.addEventListener('click', function () {
      tabs.forEach(function (x) { x.classList.remove('active'); });
      t.classList.add('active');
      var key = t.dataset.tab;
      document.querySelectorAll('.tab-panel').forEach(function (p) {
        p.classList.toggle('hidden', p.id !== 'panel-' + key);
      });
    });
  });

  /* ---------- copy the TOML shown on this page ---------- */
  var tomlPre = document.querySelector('.toml-code');
  document.querySelectorAll('[data-copy-toml]').forEach(function (btn) {
    btn.addEventListener('click', function () {
      if (!tomlPre) return;
      var text = tomlPre.textContent;
      var done = function () {
        var orig = btn.textContent;
        btn.textContent = '✓ Copied!';
        setTimeout(function () { btn.textContent = orig; }, 1600);
      };
      if (navigator.clipboard && navigator.clipboard.writeText) {
        navigator.clipboard.writeText(text).then(done, done);
      } else {
        var ta = document.createElement('textarea');
        ta.value = text; document.body.appendChild(ta); ta.select();
        try { document.execCommand('copy'); } catch (e) {}
        document.body.removeChild(ta); done();
      }
    });
  });

  /* ---------- directory: search + category filter ---------- */
  var grid = document.getElementById('recipe-grid');
  if (!grid) return;
  var cards = Array.prototype.slice.call(grid.querySelectorAll('.recipe-card'));
  var search = document.getElementById('recipe-search');
  var count = document.getElementById('recipe-count');
  var empty = document.getElementById('recipe-empty');
  var total = count ? parseInt(count.dataset.total, 10) : cards.length;
  var pills = document.querySelectorAll('.cat-pill');
  var activeCat = 'all';

  function apply() {
    var q = (search && search.value || '').trim().toLowerCase();
    var shown = 0;
    cards.forEach(function (c) {
      var catOk = activeCat === 'all' ||
        c.dataset.category === activeCat ||
        (activeCat === 'everything-free' && c.dataset.free === 'true');
      var textOk = !q || (c.dataset.search || c.dataset.name || '').indexOf(q) !== -1;
      var ok = catOk && textOk;
      c.classList.toggle('hidden', !ok);
      if (ok) shown++;
    });
    if (count) count.textContent = 'Showing ' + shown + ' of ' + total + ' recipes';
    if (empty) empty.classList.toggle('hidden', shown !== 0);
  }

  pills.forEach(function (p) {
    p.addEventListener('click', function () {
      pills.forEach(function (x) { x.classList.remove('active'); });
      p.classList.add('active');
      activeCat = p.dataset.cat;
      apply();
    });
  });
  if (search) search.addEventListener('input', apply);

  var reset = document.getElementById('reset-filters');
  if (reset) reset.addEventListener('click', function () {
    if (search) search.value = '';
    activeCat = 'all';
    pills.forEach(function (x) { x.classList.remove('active'); });
    pills[0].classList.add('active');
    apply();
  });
})();
