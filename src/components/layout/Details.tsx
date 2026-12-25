import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { X } from "lucide-react";

// What the native dialog does by itself: focus moves in, stays in and moves back, and Escape or
// a click outside closes it.
function openPlain(dialog: HTMLElement, onDismiss: () => void) {
  const before = document.activeElement as HTMLElement | null;
  const onKey = (event: KeyboardEvent) => {
    if (event.key === "Escape") return onDismiss();
    if (event.key !== "Tab") return;
    const stops = [...dialog.querySelectorAll<HTMLElement>("button, a[href], summary, select, input")].filter(
      (stop) => !stop.matches(":disabled") && stop.getClientRects().length > 0,
    );
    const at = stops.indexOf(document.activeElement as HTMLElement);
    const next = event.shiftKey ? (at <= 0 ? stops.length - 1 : at - 1) : (at + 1) % stops.length;
    event.preventDefault();
    stops[next]?.focus();
  };
  const onPress = (event: MouseEvent) => {
    if (dialog.contains(event.target as Node)) return;
    event.preventDefault();
    event.stopPropagation();
    onDismiss();
  };
  dialog.classList.add("plain");
  dialog.setAttribute("open", "");
  dialog.setAttribute("role", "dialog");
  dialog.setAttribute("aria-modal", "true");
  dialog.querySelector<HTMLElement>("button")?.focus();
  window.addEventListener("keydown", onKey);
  document.addEventListener("click", onPress, true);
  return () => {
    window.removeEventListener("keydown", onKey);
    document.removeEventListener("click", onPress, true);
    before?.focus();
  };
}

type DialogProps = { label: string; children: ReactNode; onDismiss: () => void; anchor?: HTMLElement | null };

// Native dialog focus handling and Escape, inside the existing webview. macOS before 12.3
// has no native dialogs: there the same panel opens as a plain layer instead.
export function Details({ label, children, onDismiss, anchor }: DialogProps) {
  const ref = useRef<HTMLDialogElement>(null);
  const dismiss = useRef(onDismiss);
  dismiss.current = onDismiss;
  useLayoutEffect(() => {
    const dialog = ref.current!;
    const native = typeof dialog.showModal === "function";
    const closePlain = native ? dialog.showModal() : openPlain(dialog, () => dismiss.current());
    function position() {
      if (!anchor) return;
      const box = anchor.getBoundingClientRect();
      const above = box.top > window.innerHeight - box.bottom;
      const room = above ? box.top : window.innerHeight - box.bottom;
      dialog.style.maxHeight = Math.max(160, room - 24) + "px";
      const left = box.left + (box.width - dialog.offsetWidth) / 2;
      dialog.style.left = Math.max(12, Math.min(left, window.innerWidth - dialog.offsetWidth - 12)) + "px";
      dialog.style.top = (above ? box.top - dialog.offsetHeight - 10 : box.bottom + 10) + "px";
    }
    position();
    const observer = new ResizeObserver(position);
    observer.observe(dialog);
    window.addEventListener("resize", position);
    return () => {
      window.removeEventListener("resize", position);
      observer.disconnect();
      if (closePlain) closePlain();
      else dialog.close();
      // The button that opened the panel may have made way for another one.
      if (document.activeElement === document.body || dialog.contains(document.activeElement)) anchor?.focus();
    };
  }, [anchor]);
  return (
    <dialog
      ref={ref}
      aria-label={label}
      className={anchor ? "detail" : "receipts"}
      onCancel={onDismiss}
      onClick={(event) => {
        if (event.target !== event.currentTarget) return;
        const box = event.currentTarget.getBoundingClientRect();
        if (
          event.clientX < box.left ||
          event.clientX > box.right ||
          event.clientY < box.top ||
          event.clientY > box.bottom
        )
          onDismiss();
      }}
    >
      {anchor && (
        <div className="detail-heading">
          <h2>{label}</h2>
          <button type="button" className="icon" aria-label="Close" onClick={onDismiss}>
            <X size={18} />
          </button>
        </div>
      )}
      {children}
    </dialog>
  );
}

export function Info({
  label,
  className,
  trigger,
  children,
}: {
  label: string;
  className: string;
  trigger: ReactNode;
  children: ReactNode;
}) {
  const [anchor, setAnchor] = useState<HTMLButtonElement | null>(null);
  return (
    <>
      <button
        type="button"
        className={className}
        title={label}
        aria-haspopup="dialog"
        aria-expanded={!!anchor}
        aria-label={className === "icon" ? label : undefined}
        onClick={(e) => setAnchor(e.currentTarget)}
      >
        {trigger}
      </button>
      {anchor && (
        <Details label={label} anchor={anchor} onDismiss={() => setAnchor(null)}>
          {children}
        </Details>
      )}
    </>
  );
}

export function Item({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="item">
      <span>{name}</span>
      <strong>{children}</strong>
    </div>
  );
}
