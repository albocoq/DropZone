import { useState } from "react";
import { History } from "lucide-react";
import type {
  IncomingTransferOffer,
  TransferProgress,
  TransferStatus,
} from "../../types/device";

interface RecentTransfersProps {
  transfers: TransferProgress[];
  incomingOffers: IncomingTransferOffer[];
  onAccept: (transferId: string) => Promise<void>;
  onReject: (transferId: string) => Promise<void>;
}

const STATUS_LABELS: Record<TransferStatus, string> = {
  queued: "Dans la file",
  connecting: "Connexion",
  preparing: "Préparation",
  waiting_for_acceptance: "En attente d’acceptation",
  transferring: "Transfert en cours",
  completed: "Terminé",
  rejected: "Refusé",
  failed: "Échec",
};

function formatBytes(bytes: number) {
  if (bytes < 1024) {
    return `${bytes} o`;
  }
  const units = ["Kio", "Mio", "Gio", "Tio"];
  let value = bytes / 1024;
  let unitIndex = 0;
  while (value >= 1024 && unitIndex < units.length - 1) {
    value /= 1024;
    unitIndex += 1;
  }
  return `${value.toFixed(1)} ${units[unitIndex]}`;
}

function formatSpeed(bytesPerSecond: number) {
  return `${formatBytes(bytesPerSecond)}/s`;
}

function RecentTransfers({
  transfers,
  incomingOffers,
  onAccept,
  onReject,
}: RecentTransfersProps) {
  const [offerError, setOfferError] = useState<string | null>(null);
  const [resolvingOfferId, setResolvingOfferId] = useState<string | null>(null);
  const count = transfers.length + incomingOffers.length;

  async function resolveOffer(
    transferId: string,
    decision: "accept" | "reject",
  ) {
    setResolvingOfferId(transferId);
    setOfferError(null);
    try {
      await (decision === "accept" ? onAccept(transferId) : onReject(transferId));
    } catch (error: unknown) {
      setOfferError(error instanceof Error ? error.message : String(error));
    } finally {
      setResolvingOfferId(null);
    }
  }

  return (
    <section
      className="recent-transfers glass-panel"
      aria-labelledby="recent-transfers-heading"
    >
      <div className="recent-transfers-heading">
        <div className="recent-transfers-title">
          <History aria-hidden="true" size={15} />
          <h2 id="recent-transfers-heading">Transferts récents</h2>
        </div>
        <span className="transfer-count">{count}</span>
      </div>

      {incomingOffers.length > 0 && (
        <div className="incoming-transfer-list" aria-label="Réceptions à confirmer">
          {incomingOffers.map((offer) => (
            <article className="incoming-transfer glass-panel" key={offer.transferId}>
              <div className="transfer-item-details">
                <strong>{offer.filename}</strong>
                <span>
                  {offer.senderIp} · {formatBytes(offer.totalBytes)}
                </span>
              </div>
              <div className="incoming-transfer-actions">
                <button
                  className="transfer-action transfer-action-accept"
                  type="button"
                  disabled={resolvingOfferId !== null}
                  onClick={() => void resolveOffer(offer.transferId, "accept")}
                >
                  Accepter
                </button>
                <button
                  className="transfer-action"
                  type="button"
                  disabled={resolvingOfferId !== null}
                  onClick={() => void resolveOffer(offer.transferId, "reject")}
                >
                  Refuser
                </button>
              </div>
              {offerError && resolvingOfferId === null && (
                <p className="incoming-transfer-error" role="alert">
                  {offerError}
                </p>
              )}
            </article>
          ))}
        </div>
      )}

      {transfers.length === 0 && incomingOffers.length === 0 ? (
        <p className="empty-transfers">Aucun transfert récent.</p>
      ) : (
        <div className="transfer-progress-list">
          {transfers.map((transfer) => (
            <article className="transfer-progress-item" key={transfer.transferId}>
              <div className="transfer-item-heading">
                <div className="transfer-item-details">
                  <strong>{transfer.fileName}</strong>
                  <span>
                    {transfer.direction === "outgoing" ? "Envoi" : "Réception"} ·{" "}
                    {STATUS_LABELS[transfer.status]}
                  </span>
                </div>
                <span className="transfer-percentage">
                  {Math.round(transfer.percentage)}%
                </span>
              </div>
              <progress
                className="transfer-progress-bar"
                max={100}
                value={transfer.percentage}
                aria-label={`Progression de ${transfer.fileName}`}
              />
              <div className="transfer-item-meta">
                <span>
                  {formatBytes(transfer.bytesTransferred)} /{" "}
                  {formatBytes(transfer.totalBytes)}
                </span>
                {transfer.status === "transferring" && (
                  <span>{formatSpeed(transfer.bytesPerSecond)}</span>
                )}
              </div>
            </article>
          ))}
        </div>
      )}
    </section>
  );
}

export default RecentTransfers;
