import { useState } from "react";
import { History, ShieldCheck, Smartphone } from "lucide-react";
import transferFileIcon from "../../assets/transfer-file.svg";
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
  retryableTransferIds: string[];
  canRetryTransfers: boolean;
  retryTargetName: string | null;
  onRetryTransfer: (transferId: string) => Promise<void>;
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
  retryableTransferIds,
  canRetryTransfers,
  retryTargetName,
  onRetryTransfer,
}: RecentTransfersProps) {
  const [offerError, setOfferError] = useState<{
    transferId: string;
    message: string;
  } | null>(null);
  const [resolvingOfferId, setResolvingOfferId] = useState<string | null>(null);
  const [retryingTransferId, setRetryingTransferId] = useState<string | null>(
    null,
  );
  const [retryError, setRetryError] = useState<{
    transferId: string;
    message: string;
  } | null>(null);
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
      setOfferError({
        transferId,
        message: error instanceof Error ? error.message : String(error),
      });
    } finally {
      setResolvingOfferId(null);
    }
  }

  async function retryTransfer(transferId: string) {
    setRetryingTransferId(transferId);
    setRetryError(null);
    try {
      await onRetryTransfer(transferId);
    } catch (error: unknown) {
      setRetryError({
        transferId,
        message: error instanceof Error ? error.message : String(error),
      });
    } finally {
      setRetryingTransferId(null);
    }
  }

  return (
    <>
      {incomingOffers.length > 0 && (
        <div className="incoming-offer-stack" aria-label="Réceptions à confirmer">
          {incomingOffers.map((offer) => (
            <article
              className="incoming-offer-card glass-panel"
              key={offer.transferId}
              aria-label={`Offre de transfert pour ${offer.filename}`}
            >
              <div className="incoming-offer-heading">
                <span className="incoming-device-icon" aria-hidden="true">
                  <Smartphone size={16} />
                </span>
                <div className="incoming-offer-sender">
                  <span>Transfert entrant</span>
                  <strong>{offer.senderDeviceName ?? offer.senderIp}</strong>
                </div>
                {offer.senderTrusted && (
                  <ShieldCheck
                    className="incoming-trust-indicator"
                    aria-label="Appareil approuvé"
                    size={15}
                  />
                )}
              </div>

              <div className="incoming-offer-file">
                <img src={transferFileIcon} alt="" />
                <span className="incoming-file-name" title={offer.filename}>
                  {offer.filename}
                </span>
                <span>{formatBytes(offer.totalBytes)}</span>
              </div>

              <div className="incoming-offer-actions">
                <button
                  type="button"
                  disabled={resolvingOfferId !== null}
                  onClick={() => void resolveOffer(offer.transferId, "reject")}
                >
                  Refuser
                </button>
                <button
                  className="incoming-accept"
                  type="button"
                  disabled={resolvingOfferId !== null}
                  onClick={() => void resolveOffer(offer.transferId, "accept")}
                >
                  Accepter
                </button>
              </div>
              {offerError?.transferId === offer.transferId &&
                resolvingOfferId === null && (
                  <p className="incoming-transfer-error" role="alert">
                    {offerError.message}
                  </p>
                )}
            </article>
          ))}
        </div>
      )}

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

        {transfers.length === 0 ? (
          <p className="empty-transfers">Aucun transfert récent.</p>
        ) : (
          <div className="transfer-progress-list">
            {transfers.map((transfer) => {
              const isTerminal =
                transfer.status === "completed" ||
                transfer.status === "failed" ||
                transfer.status === "rejected";
              const canRetry =
                transfer.direction === "outgoing" &&
                isTerminal &&
                retryableTransferIds.includes(transfer.transferId);

              return (
                <article
                  className="transfer-progress-item"
                  key={transfer.transferId}
                >
                  <div className="transfer-item-heading">
                    <div className="transfer-item-details">
                      <strong>{transfer.fileName}</strong>
                      <span>
                        {transfer.direction === "outgoing" ? "Envoi" : "Réception"}{" "}
                        · {STATUS_LABELS[transfer.status]}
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
                  {canRetry && (
                    <button
                      className="transfer-retry-button"
                      type="button"
                      disabled={!canRetryTransfers || retryingTransferId !== null}
                      aria-label={
                        retryTargetName
                          ? `Renvoyer ${transfer.fileName} vers ${retryTargetName}`
                          : `Choisir un appareil pour renvoyer ${transfer.fileName}`
                      }
                      onClick={() => void retryTransfer(transfer.transferId)}
                    >
                      {retryingTransferId === transfer.transferId
                        ? "Préparation…"
                        : retryTargetName
                          ? `Renvoyer vers ${retryTargetName}`
                          : "Choisir une cible pour renvoyer"}
                    </button>
                  )}
                  {retryError?.transferId === transfer.transferId && (
                    <p className="incoming-transfer-error" role="alert">
                      {retryError.message}
                    </p>
                  )}
                </article>
              );
            })}
          </div>
        )}
      </section>
    </>
  );
}

export default RecentTransfers;
