// Liquid glass etkileşimleri: imleci izleyen hafif parlama + ikon "pop" animasyonu.
// MutationObserver yok, boundingRect önbellekli, düşük kaynak / simge / azaltılmış hareket modlarında pasif.
(() => {
  const GLASS = [
    '.tool-btn',
    '.tool-btn-icon',
    '.icon-round-btn',
    '.filter-tab',
    '.pill-btn',
    '.back-pill-btn',
    '.spotlight-filter',
    '.btn-cancel',
    '.btn-primary',
    '.play-all-pill',
    '.artist-play-btn',
    '.primary-pill-btn',
    '.artist-action-btn',
    '.artist-show-all-btn',
    '.win-controls-pill .win-btn',
    '.library-view-btn',
    '.hm-btn',
    '.hm-rec-pill',
    '.modal-tab',
    '.auth-gate-tab',
    '.nav-btn',
    '.play-pause-btn',
    '.player-utility-pill .icon-btn',
    '.player-center button',
    '.heart-btn',
    '.close-overlay-btn',
    '.settings-menu-item',
    '.queue-drawer .icon-btn',
    '.queue-drawer .tool-btn',
  ].join(',');

  const reducedMotionQuery =
    typeof window.matchMedia === 'function'
      ? window.matchMedia('(prefers-reduced-motion: reduce)')
      : null;

  let frame = 0;
  let pending = null;
  let cachedTarget = null;
  let cachedRect = null;
  let cachedRectAt = 0;

  function isInteractionPaused() {
    return (
      document.hidden ||
      Boolean(reducedMotionQuery && reducedMotionQuery.matches) ||
      document.body.classList.contains('perf-low-power') ||
      document.body.classList.contains('window-minimized')
    );
  }

  function clearPointerHighlight(target) {
    if (!target) return;
    target.style.removeProperty('--mx');
    target.style.removeProperty('--my');
    if (cachedTarget === target) cachedTarget = null;
  }

  document.addEventListener(
    'pointermove',
    (event) => {
      if (isInteractionPaused()) {
        if (cachedTarget) clearPointerHighlight(cachedTarget);
        pending = null;
        return;
      }
      const target = event.target instanceof Element ? event.target.closest(GLASS) : null;
      if (!target) return;
      pending = { target, x: event.clientX, y: event.clientY };
      if (frame) return;
      frame = requestAnimationFrame(() => {
        frame = 0;
        if (!pending || isInteractionPaused()) {
          if (cachedTarget) clearPointerHighlight(cachedTarget);
          pending = null;
          return;
        }
        const now = performance.now();
        if (pending.target !== cachedTarget || now - cachedRectAt > 250) {
          cachedTarget = pending.target;
          cachedRect = cachedTarget.getBoundingClientRect();
          cachedRectAt = now;
        }
        if (cachedRect) {
          pending.target.style.setProperty('--mx', `${Math.round(pending.x - cachedRect.left)}px`);
          pending.target.style.setProperty('--my', `${Math.round(pending.y - cachedRect.top)}px`);
        }
        pending = null;
      });
    },
    { passive: true }
  );

  document.addEventListener(
    'pointerout',
    (event) => {
      const target = event.target instanceof Element ? event.target.closest(GLASS) : null;
      if (target && !target.contains(event.relatedTarget)) {
        clearPointerHighlight(target);
      }
    },
    { passive: true }
  );

  document.addEventListener(
    'pointerleave',
    () => {
      if (cachedTarget) clearPointerHighlight(cachedTarget);
      pending = null;
    },
    { passive: true }
  );

  const popSelectors = '.play-pause-btn, .heart-btn, #playerLikeBtn, .lyrics-ctl-btns button';
  document.addEventListener(
    'click',
    (event) => {
      if (isInteractionPaused()) return;
      const btn = event.target instanceof Element ? event.target.closest(popSelectors) : null;
      const icon = btn?.querySelector('i');
      if (!icon) return;
      icon.classList.remove('lg-pop');
      void icon.offsetWidth;
      icon.classList.add('lg-pop');
      icon.addEventListener('animationend', () => icon.classList.remove('lg-pop'), { once: true });
    },
    { passive: true }
  );
})();
