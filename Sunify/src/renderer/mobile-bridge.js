// mobile-bridge.js — Sunify Android WebView köprüsü (masaüstünde pasiftir)
(function initSunifyMobileBridge() {
  const params = new URLSearchParams(location.search);
  const isMobile = params.get('mobile') === '1' || Boolean(window.SunifyAndroidBridge);
  if (!isMobile) return;

  document.documentElement.classList.add('is-mobile');
  document.addEventListener('DOMContentLoaded', () => {
    document.body.classList.add('is-mobile');
    const capsule = document.querySelector('.player-floating-capsule');
    const left = capsule?.querySelector('.player-left');
    const center = capsule?.querySelector('.player-center');
    const right = capsule?.querySelector('.player-right');
    if (capsule && left && center && right) {
      capsule.style.setProperty('display', 'grid', 'important');
      capsule.style.setProperty('grid-template-columns', 'minmax(0, 1fr) auto auto', 'important');
      capsule.style.setProperty('align-items', 'center', 'important');
      capsule.style.setProperty('gap', '8px', 'important');
      left.style.setProperty('grid-column', '1', 'important');
      left.style.setProperty('grid-row', '1', 'important');
      left.style.setProperty('position', 'relative', 'important');
      left.style.setProperty('min-width', '0', 'important');
      left.style.setProperty('max-width', 'none', 'important');
      left.style.setProperty('width', '100%', 'important');
      center.style.setProperty('grid-column', '2', 'important');
      center.style.setProperty('grid-row', '1', 'important');
      center.style.setProperty('position', 'relative', 'important');
      center.style.setProperty('left', 'auto', 'important');
      center.style.setProperty('top', 'auto', 'important');
      center.style.setProperty('transform', 'none', 'important');
      right.style.setProperty('grid-column', '3', 'important');
      right.style.setProperty('grid-row', '1', 'important');
      right.style.setProperty('position', 'relative', 'important');
    }
  });

  if (window.sunifyAPI) return;

  const bridge = window.SunifyAndroidBridge;
  let mediaControlCallback = null;

  window.__sunifyOnAndroidMediaAction = (action, value) => {
    if (typeof mediaControlCallback === 'function') {
      mediaControlCallback(action, value);
    }
  };

  window.sunifyAPI = {
    minimizeWindow: () => {},
    maximizeWindow: () => {},
    closeWindow: () => {},
    toggleFullscreen: () => {},
    updateDiscordPresence: () => {},
    clearDiscordPresence: () => {},
    onPlayRequest: () => {},
    getDiscordAccountProfile: async () => null,
    onDiscordAccountProfile: () => {},
    chooseMusicFolders: async () => [],
    openDownloadsFolder: async () => 'İndirilenler uygulama içi önbellekte saklanır.',
    openCacheFolder: async () => 'Önbellek uygulama içi önbellekte saklanır.',
    installUpdateFromUrl: async () => 'Güncellemeler GitHub Releases üzerinden APK olarak yüklenir.',
    getAppVersion: async () => {
      try {
        return bridge?.getAppVersion ? String(bridge.getAppVersion()) : '1.2.1';
      } catch {
        return '1.2.1';
      }
    },
    getDiagnostics: async () => ({ ready: true, platform: 'android', engine: 'NewPipeExtractor' }),
    getSecureAuthValue: (key) => {
      try {
        const val = bridge?.getSecureAuthValue ? bridge.getSecureAuthValue(String(key)) : null;
        return val === '' || val === null || val === undefined ? null : String(val);
      } catch {
        return null;
      }
    },
    setSecureAuthValue: (key, value) => {
      try {
        return Boolean(bridge?.setSecureAuthValue?.(String(key), String(value)));
      } catch {
        return false;
      }
    },
    deleteSecureAuthValue: (key) => {
      try {
        bridge?.deleteSecureAuthValue?.(String(key));
        return true;
      } catch {
        return false;
      }
    },
    updateMiniPlayerSettings: () => {},
    updateMiniPlayerOpacity: () => {},
    updateMiniPlayerState: (state) => {
      try {
        if (bridge?.updatePlaybackNotification && state) {
          bridge.updatePlaybackNotification(JSON.stringify(state));
        }
      } catch {}
    },
    toggleMiniPlayer: () => {},
    updateCloseToTray: () => {},
    onMiniPlayerStateRequest: () => {},
    onMiniPlayerControl: (cb) => {
      mediaControlCallback = cb;
    },
    onWindowMinimizedState: () => {},
  };
})();
