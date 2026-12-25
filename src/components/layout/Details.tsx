import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { X } from "lucide-react";

type DialogProps = { label: string; children: ReactNode; onDismiss: () => void; anchor?: HTMLElement | null };

// Native dialog focus handling and Escape, inside the existing webview.
export function Details({ label, children, onDismiss, anchor }: DialogProps) {
  const ref = useRef<HTMLDialogElement>(null);
  useLayoutEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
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
      dialog.close();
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
