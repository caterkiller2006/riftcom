(async () => {
  const { invoke } = window.__TAURI__.core;
  const info = await invoke('app_info');
  if (!info.auto_update) return; // maj.sh verra que rien n'a été demandé au serveur
  await invoke('update_download');
  // .deb : maj.sh refuse la première demande d'administrateur ; la mise à jour doit rester prête.
  if (await invoke('update_install') === false) await invoke('update_install');
})();
