const elements = {
  title: document.getElementById('title'),
  artist: document.getElementById('artist'),
  cover: document.getElementById('cover'),
  progress: document.getElementById('progress'),
  time: document.getElementById('time'),
  volume: document.getElementById('volume-control'),
  volumeSlider: document.getElementById('volume-slider'),
  volumeToggle: document.getElementById('volume-toggle'),
};
const miniPlayer = document.querySelector('.mini-player');
const DEFAULT_ACCENT = '#818cf8';
const FALLBACK_COVER =
  "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 64 64'%3E%3Cdefs%3E%3ClinearGradient id='g' x1='0' y1='0' x2='1' y2='1'%3E%3Cstop offset='0' stop-color='%2328304a'/%3E%3Cstop offset='1' stop-color='%23131726'/%3E%3C/linearGradient%3E%3C/defs%3E%3Crect width='64' height='64' fill='url(%23g)'/%3E%3Ccircle cx='32' cy='32' r='13' fill='none' stroke='%2394a3b8' stroke-opacity='.55' stroke-width='2.5'/%3E%3Ccircle cx='32' cy='32' r='4' fill='%23a5b4fc' fill-opacity='.75'/%3E%3C/svg%3E";
let volumeDragging = false;
let lastAudibleVolume = 0.8;

document.querySelectorAll('[data-action]').forEach((button) => {
  button.addEventListener('click', () => window.miniPlayerAPI.action(button.dataset.action));
});

elements.cover.addEventListener('error', () => {
  if (elements.cover.getAttribute('src') !== FALLBACK_COVER) {
    elements.cover.src = FALLBACK_COVER;
  }
  elements.cover.classList.add('is-fallback');
});

document.addEventListener('keydown', (event) => {
  if (event.code !== 'Space' || event.repeat) return;
  const active = document.activeElement;
  if (
    active &&
    (active.tagName === 'BUTTON' ||
      active.tagName === 'INPUT' ||
      active.tagName === 'TEXTAREA' ||
      active.tagName === 'SELECT' ||
      active.isContentEditable)
  ) {
    return;
  }
  event.preventDefault();
  window.miniPlayerAPI.action('toggle');
});

document.getElementById('seek-track').addEventListener('click', (event) => {
  const bounds = event.currentTarget.getBoundingClientRect();
  const fraction = bounds.width > 0 ? Math.max(0, Math.min(1, (event.clientX - bounds.left) / bounds.width)) : 0;
  window.miniPlayerAPI.action('seek', fraction);
});

function paintVolume(volume) {
  const value = Math.max(0, Math.min(1, Number(volume) || 0));
  elements.volumeSlider.value = String(value);
  elements.volumeSlider.style.setProperty('--fill', `${Math.round(value * 100)}%`);
  elements.volume.classList.toggle('is-muted', value === 0);
  elements.volumeSlider.title = `Ses düzeyi: %${Math.round(value * 100)}`;
}

function sendVolume(volume) {
  const value = Math.max(0, Math.min(1, Number(volume) || 0));
  if (value > 0) lastAudibleVolume = value;
  paintVolume(value);
  window.miniPlayerAPI.action('volume', value);
}

elements.volumeSlider.addEventListener('pointerdown', () => {
  volumeDragging = true;
});
window.addEventListener('pointerup', () => {
  volumeDragging = false;
});
elements.volumeSlider.addEventListener('input', (event) => sendVolume(event.target.value));
elements.volumeToggle.addEventListener('click', () => {
  const current = Number(elements.volumeSlider.value) || 0;
  sendVolume(current > 0 ? 0 : lastAudibleVolume || 0.8);
});
elements.volume.addEventListener(
  'wheel',
  (event) => {
    event.preventDefault();
    const current = Number(elements.volumeSlider.value) || 0;
    sendVolume(current + (event.deltaY < 0 ? 0.05 : -0.05));
  },
  { passive: false }
);

window.miniPlayerAPI.onSize((size) => {
  document.body.dataset.size = ['small', 'medium', 'large'].includes(size) ? size : 'medium';
});

window.miniPlayerAPI.onOpacity((opacity) => {
  const value = Math.max(0.35, Math.min(1, Number(opacity) || 0.88));
  miniPlayer.style.setProperty('--glass-opacity', String(value));
});

window.miniPlayerAPI.onState((state) => {
  const title = state.title || 'Sunify';
  const artist = state.artist || 'Bir şarkı seç';
  if (elements.title.textContent !== title) elements.title.textContent = title;
  if (elements.artist.textContent !== artist) elements.artist.textContent = artist;
  const nextCover = state.thumbnail || FALLBACK_COVER;
  if (elements.cover.getAttribute('src') !== nextCover) {
    elements.cover.src = nextCover;
  }
  elements.cover.classList.toggle('is-fallback', !state.thumbnail);
  elements.progress.style.width = `${Math.max(0, Math.min(100, Number(state.progress) || 0))}%`;
  elements.time.textContent = `${state.elapsed} / ${state.duration}`;
  if (!volumeDragging && Number.isFinite(Number(state.volume))) {
    if (Number(state.volume) > 0) lastAudibleVolume = Number(state.volume);
    paintVolume(state.volume);
  }
  miniPlayer.classList.toggle('is-playing', Boolean(state.playing));
  miniPlayer.style.setProperty('--accent', state.accent || DEFAULT_ACCENT);
});

window.miniPlayerAPI.ready();
