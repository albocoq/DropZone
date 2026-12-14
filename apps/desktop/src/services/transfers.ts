import { invoke } from "@tauri-apps/api/core";
import type {
  IncomingTransferOffer,
  TransferProgress,
} from "../types/device";

export const INCOMING_TRANSFER_EVENT = "transfer://incoming-offer";
export const TRANSFER_PROGRESS_EVENT = "transfer://progress";

export function startFileTransfers(deviceId: string, paths: string[]) {
  return invoke<string[]>("start_file_transfers", { deviceId, paths });
}

export function listPendingIncomingTransfers() {
  return invoke<IncomingTransferOffer[]>("list_pending_incoming_transfers");
}

export function acceptIncomingTransfer(transferId: string) {
  return invoke<void>("accept_incoming_transfer", { transferId });
}

export function rejectIncomingTransfer(transferId: string) {
  return invoke<void>("reject_incoming_transfer", { transferId });
}

export type { IncomingTransferOffer, TransferProgress };
