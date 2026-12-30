/**
 * Takes every key press away from the page until the returned function is called.
 * `onleave` runs when the window loses focus, because key releases no longer arrive then.
 */
export function captureKeys(onkey: (event: KeyboardEvent, down: boolean) => void, onleave: () => void): () => void {
  const listen = (event: KeyboardEvent) => {
    // A pop-up needs its own keys, Esc above all.
    if (document.querySelector("dialog[open]")) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    onkey(event, event.type === "keydown");
  };
  window.addEventListener("keydown", listen, true);
  window.addEventListener("keyup", listen, true);
  window.addEventListener("blur", onleave);
  return () => {
    window.removeEventListener("keydown", listen, true);
    window.removeEventListener("keyup", listen, true);
    window.removeEventListener("blur", onleave);
  };
}
