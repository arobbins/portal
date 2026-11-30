function openDialogFromHash() {
  const id = decodeURIComponent(location.hash.slice(1));
  const dialog = id && document.getElementById(id);
  if (!(dialog instanceof HTMLDialogElement)) return;
  history.replaceState(null, "", location.pathname + location.search);
  if (!dialog.open) dialog.showModal();
}

openDialogFromHash();
window.addEventListener("hashchange", openDialogFromHash);
