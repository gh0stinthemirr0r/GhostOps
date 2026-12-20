/** Mount a conditional dialog in the top layer. Its owner controls dismissal,
 * so a pending operation can keep the dialog open until it finishes. */
export function modal(dialog: HTMLDialogElement, dismiss: () => void) {
  const opener = document.activeElement;
  let backdropStart = false;

  function outside(event: MouseEvent) {
    if (event.target !== dialog) return false;
    const rect = dialog.getBoundingClientRect();
    return event.clientX < rect.left || event.clientX > rect.right ||
      event.clientY < rect.top || event.clientY > rect.bottom;
  }

  function onPointerDown(event: PointerEvent) {
    backdropStart = outside(event);
  }
  function onClick(event: MouseEvent) {
    if (backdropStart && outside(event)) dismiss();
    backdropStart = false;
  }
  function onCancel(event: Event) {
    event.preventDefault();
    dismiss();
  }

  dialog.addEventListener('pointerdown', onPointerDown);
  dialog.addEventListener('click', onClick);
  dialog.addEventListener('cancel', onCancel);
  dialog.showModal();

  return {
    update(next: () => void) {
      dismiss = next;
    },
    destroy() {
      dialog.removeEventListener('pointerdown', onPointerDown);
      dialog.removeEventListener('click', onClick);
      dialog.removeEventListener('cancel', onCancel);
      dialog.close();
      // Svelte can detach the node before close() can restore focus.
      if (document.activeElement === document.body && opener instanceof HTMLElement && opener.isConnected) {
        opener.focus({ preventScroll: true });
      }
    }
  };
}
