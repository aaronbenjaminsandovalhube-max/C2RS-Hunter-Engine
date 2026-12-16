/* C2RS Hunter Engine — Zola site JS: nav, tabs, copy TOML, directory search/filter.
   Every part checks for its own markup, so one script serves every page. */
(function () {
  'use strict';

  var $ = function (sel, root) { return (root || document).querySelector(sel); };
  var $$ = function (sel, root) { return Array.prototype.slice.call((root || document).querySelectorAll(sel)); };

  /* ---------- mobile nav toggle ---------- */
  var toggle = $('.nav-toggle');
  var nav = $('#site-nav');
  if (toggle && nav) {
    var setOpen = function (open) {
      toggle.setAttribute('aria-expanded', open ? 'true' : 'false');
      nav.classList.toggle('open', open);
    };
    toggle.addEventListener('click', function () {
      setOpen(toggle.getAttribute('aria-expanded') !== 'true');
    });
    document.addEventListener('keydown', function (e) {
      if (e.key === 'Escape' && nav.classList.contains('open')) { setOpen(false); toggle.focus(); }
    });
  }

  /* ---------- docs dropdown: close on outside click and Escape ---------- */
  $$('.docs-menu').forEach(function (menu) {
    var summary = $('summary', menu);
    document.addEventListener('click', function (e) {
      if (menu.open && !menu.contains(e.target)) menu.open = false;
    });
    menu.addEventListener('keydown', function (e) {
      if (e.key === 'Escape' && menu.open) { menu.open = false; if (summary) summary.focus(); e.stopPropagation(); }
    });
  });

  /* ---------- recipe detail: accessible tabs with #hash links ---------- */
  var tabs = $$('.tab[role="tab"]');
  if (tabs.length) {
    var select = function (tab, focus, updateHash) {
      tabs.forEach(function (t) {
        var on = t === tab;
        t.classList.toggle('active', on);
        t.setAttribute('aria-selected', on ? 'true' : 'false');
        if (on) t.removeAttribute('tabindex'); else t.setAttribute('tabindex', '-1');
        var panel = document.getElementById(t.getAttribute('aria-controls'));
        if (panel) panel.classList.toggle('hidden', !on);
      });
      if (focus) tab.focus();
      if (updateHash && history.replaceState) {
        var key = tab.dataset.tab;
        history.replaceState(null, '', key === tabs[0].dataset.tab ? location.pathname + location.search : '#' + key);
      }
    };
    tabs.forEach(function (t, i) {
      t.addEventListener('click', function () { select(t, false, true); });
      t.addEventListener('keydown', function (e) {
        var next = null;
        if (e.key === 'ArrowRight') next = tabs[(i + 1) % tabs.length];
        else if (e.key === 'ArrowLeft') next = tabs[(i - 1 + tabs.length) % tabs.length];
        else if (e.key === 'Home') next = tabs[0];
        else if (e.key === 'End') next = tabs[tabs.length - 1];
        if (next) { e.preventDefault(); select(next, true, true); }
      });
    });
    var fromHash = function () {
      var key = location.hash.replace('#', '');
      var match = tabs.filter(function (t) { return t.dataset.tab === key; })[0];
      if (match) select(match, false, false);
    };
    fromHash();
    window.addEventListener('hashchange', fromHash);
  }

  /* ---------- copy the TOML shown on this page ---------- */
  var tomlPre = $('.toml-code');
  $$('[data-copy-toml]').forEach(function (btn) {
    var label = btn.textContent;
    var timer = null;
    var show = function (text, ok) {
      btn.textContent = text;
      btn.classList.toggle('copied', ok);
      btn.classList.toggle('copy-failed', !ok);
      clearTimeout(timer);
      timer = setTimeout(function () {
        btn.textContent = label;
        btn.classList.remove('copied', 'copy-failed');
      }, ok ? 1800 : 3500);
    };
    var fallback = function (text) {
      var ta = document.createElement('textarea');
      ta.value = text;
      ta.setAttribute('readonly', '');
      ta.style.position = 'fixed'; ta.style.opacity = '0';
      document.body.appendChild(ta); ta.select();
      var ok = false;
      try { ok = document.execCommand('copy'); } catch (e) { ok = false; }
      document.body.removeChild(ta);
      return ok;
    };
    btn.addEventListener('click', function () {
      if (!tomlPre) return;
      var text = tomlPre.textContent;
      var succeed = function () { show('✓ Copied', true); };
      var fail = function () {
        if (fallback(text)) { succeed(); return; }
        show('Copy failed, select the text', false);
      };
      if (navigator.clipboard && navigator.clipboard.writeText) {
        navigator.clipboard.writeText(text).then(succeed, fail);
      } else {
        fail();
      }
    });
  });

  /* ---------- directory: search + category filter, kept in the URL ---------- */
  var grid = document.getElementById('recipe-grid');
  if (grid) {
    var cards = $$('.recipe-card', grid);
    var search = document.getElementById('recipe-search');
    var count = document.getElementById('recipe-count');
    var empty = document.getElementById('recipe-empty');
    var total = count ? parseInt(count.dataset.total, 10) : cards.length;
    var pills = $$('.cat-pill');
    var activeCat = 'all';

    var setPill = function (cat) {
      var found = false;
      pills.forEach(function (p) {
        var on = p.dataset.cat === cat;
        if (on) found = true;
        p.classList.toggle('active', on);
        p.setAttribute('aria-pressed', on ? 'true' : 'false');
      });
      if (!found && pills.length) { pills[0].classList.add('active'); pills[0].setAttribute('aria-pressed', 'true'); cat = 'all'; }
      activeCat = cat;
    };

    var writeUrl = function (q) {
      if (!history.replaceState || !window.URLSearchParams) return;
      var params = new URLSearchParams(location.search);
      if (q) params.set('q', q); else params.delete('q');
      if (activeCat !== 'all') params.set('cat', activeCat); else params.delete('cat');
      var s = params.toString();
      history.replaceState(null, '', location.pathname + (s ? '?' + s : '') + location.hash);
    };

    var apply = function () {
      var q = (search && search.value || '').trim().toLowerCase();
      var shown = 0;
      cards.forEach(function (c) {
        var catOk = activeCat === 'all' ||
          c.dataset.category === activeCat ||
          (activeCat === 'everything-free' && c.dataset.free === 'true');
        var textOk = !q || (c.dataset.search || '').indexOf(q) !== -1;
        var ok = catOk && textOk;
        c.classList.toggle('hidden', !ok);
        if (ok) shown++;
      });
      if (count) count.textContent = shown === total
        ? total + ' recipes'
        : 'Showing ' + shown + ' of ' + total + ' recipes';
      if (empty) empty.classList.toggle('hidden', shown !== 0);
      writeUrl(q);
    };

    pills.forEach(function (p) {
      p.addEventListener('click', function () { setPill(p.dataset.cat); apply(); });
    });
    if (search) search.addEventListener('input', apply);

    var reset = document.getElementById('reset-filters');
    if (reset) reset.addEventListener('click', function () {
      if (search) search.value = '';
      setPill('all');
      apply();
      if (search) search.focus();
    });

    if (window.URLSearchParams) {
      var params = new URLSearchParams(location.search);
      if (search && params.get('q')) search.value = params.get('q');
      setPill(params.get('cat') || 'all');
    }
    apply();
  }
})();
