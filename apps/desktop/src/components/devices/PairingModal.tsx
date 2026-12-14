import { useEffect } from "react";
import { LoaderCircle, ShieldCheck, X } from "lucide-react";
import type { LocalDevice, PairingSession } from "../../types/device";

interface PairingModalProps {
  device: LocalDevice | null;
  session: PairingSession | null;
  isConnecting: boolean;
  isConfirming: boolean;
  error: string | null;
  onConfirm: () => void;
  onCancel: () => void;
}

function PairingModal({
  device,
  session,
  isConnecting,
  isConfirming,
  error,
  onConfirm,
  onCancel,
}: PairingModalProps) {
  useEffect(() => {
    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        onCancel();
      }
    }

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [onCancel]);

  const deviceName = session?.deviceName ?? device?.displayName ?? "cet appareil";

  return (
    <div className="pairing-overlay">
      <section
        aria-labelledby="pairing-modal-title"
        aria-modal="true"
        className="pairing-modal glass-panel"
        role="dialog"
      >
        <div className="pairing-modal-heading">
          <div className="pairing-modal-icon">
            <ShieldCheck aria-hidden="true" size={18} />
          </div>
          <button
            aria-label="Annuler l’appairage"
            className="pairing-close-button"
            onClick={onCancel}
            type="button"
          >
            <X aria-hidden="true" size={17} />
          </button>
        </div>

        <p className="eyebrow">Appairage sécurisé</p>
        <h2 id="pairing-modal-title">Vérifier {deviceName}</h2>
        <p className="pairing-description">
          Comparez ce code avec celui affiché sur l’autre appareil. Confirmez
          uniquement s’ils sont identiques.
        </p>

        <div aria-busy={isConnecting} aria-live="polite" className="pairing-code">
          {isConnecting ? (
            <LoaderCircle aria-label="Connexion en cours" className="pairing-spinner" />
          ) : (
            session?.verificationCode ?? "------"
          )}
        </div>

        {session && (
          <p className="pairing-expiry">Ce code expire dans cinq minutes.</p>
        )}
        {error && (
          <p className="pairing-error" role="alert">
            {error}
          </p>
        )}

        <div className="pairing-actions">
          <button
            className="pairing-button pairing-button-secondary"
            disabled={isConfirming}
            onClick={onCancel}
            type="button"
          >
            Annuler
          </button>
          <button
            className="pairing-button pairing-button-primary"
            disabled={!session || isConnecting || isConfirming}
            onClick={onConfirm}
            type="button"
          >
            {isConfirming ? "Confirmation…" : "Confirmer"}
          </button>
        </div>
      </section>
    </div>
  );
}

export default PairingModal;
