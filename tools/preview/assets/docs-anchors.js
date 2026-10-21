"use strict";
/* docsify plugin: a link to #/page?id=section on the page already shown does not scroll in docsify (and the target can land under the fixed bar);
   scroll to the section on every hash change and after every render. */
(() => {
  const target = () => {
    const m = /[?&]id=([^&]*)/.exec(location.hash);
    return m ? document.getElementById(decodeURIComponent(m[1])) : null;
  };
  // docsify animates its own scroll for about a second after a render: aim again after it, unless the reader has scrolled meanwhile
  let timers = [];
  const jump = () => { if (!window.__hubRestore) target()?.scrollIntoView({ block: "start" }); };
  const aim = () => {
    timers.forEach(clearTimeout);
    timers = [60, 500, 1200, 2200].map(t => setTimeout(jump, t));
  };
  for (const ev of ["wheel", "touchstart", "keydown", "mousedown"]) window.addEventListener(ev, () => timers.forEach(clearTimeout), { passive: true });
  window.addEventListener("hashchange", aim);
  window.$docsify = window.$docsify || {};
  window.$docsify.plugins = (window.$docsify.plugins || []).concat(hook => hook.doneEach(aim));
})();
