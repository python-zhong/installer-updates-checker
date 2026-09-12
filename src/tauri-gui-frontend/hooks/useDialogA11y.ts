import { useEffect, useRef } from "react";

/**
 * Dialog accessibility for overlay components that render their own markup.
 *
 * The shared `Modal` in `components/repository/BasicDialogs.tsx` has this
 * behaviour built in, but several larger dialogs render bespoke overlays and
 * had none of it: no dialog role for screen readers, no Escape, and Tab walked
 * straight out into the page behind the overlay.
 *
 * Usage:
 *
 *     const dialogRef = useDialogA11y({ onClose });
 *     return <div ref={dialogRef} role="dialog" aria-modal="true" aria-labelledby={titleId}>…
 *
 * The hook only handles behaviour; the caller keeps control of the markup, so
 * these dialogs did not have to be rewritten around the shared component.
 */

const FOCUSABLE = [
    "a[href]",
    "button:not([disabled])",
    "input:not([disabled])",
    "select:not([disabled])",
    "textarea:not([disabled])",
    '[tabindex]:not([tabindex="-1"])',
].join(", ");

/**
 * Controls worth focusing when a dialog opens. The close button also matches
 * `FOCUSABLE`, but focusing it would make a reflexive Enter press dismiss the
 * dialog instead of activating the primary action.
 */
const PREFERRED_FOCUS = "input:not([disabled]), select:not([disabled]), textarea:not([disabled])";

export function useDialogA11y({
    onClose,
    active = true,
}: {
    /** Called when Escape is pressed. Omit to disable Escape handling. */
    onClose?: () => void;
    /** Set false to keep the hook inert (e.g. while a parent modal is closed). */
    active?: boolean;
}) {
    const dialogRef = useRef<HTMLDivElement>(null);
    const restoreFocusRef = useRef<Element | null>(null);

    // Focus in on open, and hand focus back to whatever had it on close.
    useEffect(() => {
        if (!active) return;
        restoreFocusRef.current = document.activeElement;

        const dialog = dialogRef.current;
        const target =
            dialog?.querySelector<HTMLElement>(PREFERRED_FOCUS) ??
            dialog?.querySelector<HTMLElement>(FOCUSABLE);
        (target ?? dialog)?.focus();

        return () => {
            const previous = restoreFocusRef.current;
            if (previous instanceof HTMLElement && document.contains(previous)) {
                previous.focus();
            }
        };
    }, [active]);

    // Escape closes; Tab cycles within the dialog.
    useEffect(() => {
        if (!active) return;

        const onKeyDown = (e: KeyboardEvent) => {
            if (e.key === "Escape" && onClose) {
                e.stopPropagation();
                onClose();
                return;
            }
            if (e.key !== "Tab") return;

            const dialog = dialogRef.current;
            if (!dialog) return;

            const focusable = Array.from(dialog.querySelectorAll<HTMLElement>(FOCUSABLE));
            if (focusable.length === 0) {
                // Nothing to focus: keep focus on the dialog rather than
                // letting Tab escape to the page behind the overlay.
                e.preventDefault();
                dialog.focus();
                return;
            }

            const first = focusable[0];
            const last = focusable[focusable.length - 1];
            const current = document.activeElement;

            if (e.shiftKey && (current === first || current === dialog)) {
                e.preventDefault();
                last.focus();
            } else if (!e.shiftKey && current === last) {
                e.preventDefault();
                first.focus();
            }
        };

        // Capture phase, so a dialog can take Escape before an outer handler.
        document.addEventListener("keydown", onKeyDown, true);
        return () => document.removeEventListener("keydown", onKeyDown, true);
    }, [onClose, active]);

    return dialogRef;
}
