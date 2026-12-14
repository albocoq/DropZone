import { create } from "zustand";

export type ToastKind = "success" | "error" | "info" | "warning";

export interface ToastMessage {
  id: number;
  kind: ToastKind;
  title: string;
  description?: string;
}

interface ToastStore {
  toasts: ToastMessage[];
  addToast: (toast: ToastMessage) => void;
  dismissToast: (id: number) => void;
}

let nextToastId = 0;

export const useToastStore = create<ToastStore>((set) => ({
  toasts: [],
  addToast: (toast) =>
    set((state) => ({ toasts: [...state.toasts, toast].slice(-4) })),
  dismissToast: (id) =>
    set((state) => ({
      toasts: state.toasts.filter((toast) => toast.id !== id),
    })),
}));

export function showToast(
  toast: Omit<ToastMessage, "id">,
): number {
  const id = ++nextToastId;
  useToastStore.getState().addToast({ ...toast, id });
  return id;
}
