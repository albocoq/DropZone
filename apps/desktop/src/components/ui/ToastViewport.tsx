import { useEffect } from "react";
import {
  AlertCircle,
  CheckCircle2,
  Info,
  TriangleAlert,
  X,
} from "lucide-react";
import {
  useToastStore,
  type ToastMessage,
} from "../../stores/toastStore";

const TOAST_ICONS = {
  success: CheckCircle2,
  error: AlertCircle,
  info: Info,
  warning: TriangleAlert,
};

function ToastCard({ toast }: { toast: ToastMessage }) {
  const dismissToast = useToastStore((state) => state.dismissToast);
  const Icon = TOAST_ICONS[toast.kind];

  useEffect(() => {
    const timer = window.setTimeout(
      () => dismissToast(toast.id),
      toast.kind === "error" ? 7000 : 5000,
    );
    return () => window.clearTimeout(timer);
  }, [dismissToast, toast.id, toast.kind]);

  return (
    <article
      className={`toast-card toast-card-${toast.kind} glass-panel`}
      role={toast.kind === "error" ? "alert" : "status"}
    >
      <Icon aria-hidden="true" size={17} />
      <div className="toast-copy">
        <strong>{toast.title}</strong>
        {toast.description && <span>{toast.description}</span>}
      </div>
      <button
        className="toast-dismiss"
        type="button"
        aria-label="Fermer la notification"
        onClick={() => dismissToast(toast.id)}
      >
        <X aria-hidden="true" size={14} />
      </button>
    </article>
  );
}

function ToastViewport() {
  const toasts = useToastStore((state) => state.toasts);

  return (
    <div
      className="toast-viewport"
      aria-label="Notifications"
      aria-live="polite"
      aria-relevant="additions text"
    >
      {toasts.map((toast) => (
        <ToastCard key={toast.id} toast={toast} />
      ))}
    </div>
  );
}

export default ToastViewport;
