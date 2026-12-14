import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  acceptIncomingTransfer,
  INCOMING_TRANSFER_EVENT,
  listPendingIncomingTransfers,
  rejectIncomingTransfer,
  TRANSFER_PROGRESS_EVENT,
} from "../../services/transfers";
import type {
  IncomingTransferOffer,
  TransferProgress,
} from "../../types/device";

function mergeOffers(
  current: IncomingTransferOffer[],
  additions: IncomingTransferOffer[],
) {
  const offers = new Map(current.map((offer) => [offer.transferId, offer]));
  additions.forEach((offer) => offers.set(offer.transferId, offer));
  return [...offers.values()];
}

export function useTransferEvents() {
  const [offers, setOffers] = useState<IncomingTransferOffer[]>([]);
  const [transfers, setTransfers] = useState<TransferProgress[]>([]);

  useEffect(() => {
    let disposed = false;
    let unlisteners: Array<() => void> = [];

    void Promise.all([
      listen<IncomingTransferOffer>(INCOMING_TRANSFER_EVENT, ({ payload }) => {
        setOffers((current) => mergeOffers(current, [payload]));
      }),
      listen<TransferProgress>(TRANSFER_PROGRESS_EVENT, ({ payload }) => {
        setTransfers((current) => {
          const next = current.filter(
            (transfer) => transfer.transferId !== payload.transferId,
          );
          return [...next, payload].slice(-20);
        });
        if (
          payload.status === "completed" ||
          payload.status === "rejected" ||
          payload.status === "failed"
        ) {
          setOffers((current) =>
            current.filter((offer) => offer.transferId !== payload.transferId),
          );
        }
      }),
    ])
      .then(async (stopListening) => {
        if (disposed) {
          stopListening.forEach((stop) => stop());
          return;
        }
        unlisteners = stopListening;
        const pending = await listPendingIncomingTransfers();
        if (!disposed) {
          setOffers((current) => mergeOffers(current, pending));
        }
      })
      .catch((error: unknown) => {
        console.error("Failed to listen for file transfer events", error);
      });

    return () => {
      disposed = true;
      unlisteners.forEach((stop) => stop());
    };
  }, []);

  const accept = useCallback(async (transferId: string) => {
    await acceptIncomingTransfer(transferId);
    setOffers((current) =>
      current.filter((offer) => offer.transferId !== transferId),
    );
  }, []);

  const reject = useCallback(async (transferId: string) => {
    await rejectIncomingTransfer(transferId);
    setOffers((current) =>
      current.filter((offer) => offer.transferId !== transferId),
    );
  }, []);

  return { offers, transfers, accept, reject };
}
