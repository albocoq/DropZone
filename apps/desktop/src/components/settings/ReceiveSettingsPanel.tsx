import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  FolderOpen,
  ShieldCheck,
  ToggleLeft,
  ToggleRight,
} from "lucide-react";
import { getLocalIdentity, type LocalIdentity } from "../../services/identity";
import {
  getReceiveSettings,
  setReceiveDirectory,
  setReceivingEnabled,
  type ReceiveSettings,
} from "../../services/receiveSettings";

function ReceiveSettingsPanel() {
  const [settings, setSettings] = useState<ReceiveSettings | null>(null);
  const [identity, setIdentity] = useState<LocalIdentity | null>(null);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let disposed = false;
    void Promise.all([getReceiveSettings(), getLocalIdentity()])
      .then(([receiveSettings, localIdentity]) => {
        if (!disposed) {
          setSettings(receiveSettings);
          setIdentity(localIdentity);
          setLoading(false);
        }
      })
      .catch((loadError: unknown) => {
        if (!disposed) {
          setError(loadError instanceof Error ? loadError.message : String(loadError));
          setLoading(false);
        }
      });

    return () => {
      disposed = true;
    };
  }, []);

  async function chooseDestination() {
    setError(null);
    try {
      const selection = await open({
        directory: true,
        multiple: false,
        title: "Choisir le dossier de réception",
      });
      if (typeof selection !== "string") {
        return;
      }

      setBusy(true);
      setSettings(await setReceiveDirectory(selection));
    } catch (changeError: unknown) {
      setError(changeError instanceof Error ? changeError.message : String(changeError));
    } finally {
      setBusy(false);
    }
  }

  async function toggleReceiving() {
    if (!settings) {
      return;
    }
    setBusy(true);
    setError(null);
    try {
      setSettings(await setReceivingEnabled(!settings.receivingEnabled));
    } catch (changeError: unknown) {
      setError(changeError instanceof Error ? changeError.message : String(changeError));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section
      className="settings-card glass-panel preferences-card"
      aria-labelledby="receive-settings-title"
    >
      <div className="settings-card-heading">
        <div className="settings-icon">
          <ShieldCheck aria-hidden="true" size={18} />
        </div>
        <div>
          <h2 id="receive-settings-title">Préférences</h2>
          <p>
            Configure ton identité, le dossier de réception et les protections
            des transferts.
          </p>
        </div>
      </div>

      {loading ? (
        <p className="settings-message">Chargement des réglages…</p>
      ) : settings && identity ? (
        <>
          <div className="setting-row">
            <label className="setting-copy" htmlFor="device-display-name">
              <strong>Nom de l’appareil</strong>
              <span>Le nom système affiché aux appareils proches.</span>
            </label>
            <input
              className="preference-input"
              id="device-display-name"
              readOnly
              value={identity.deviceName}
              aria-describedby="device-name-note"
            />
          </div>

          <p className="preference-note" id="device-name-note">
            La modification du nom n’est pas encore prise en charge.
          </p>

          <div className="setting-row setting-destination-row">
            <div className="setting-copy">
              <strong>Dossier de réception</strong>
              <span className="destination-path" title={settings.destinationDir}>
                {settings.destinationDir}
              </span>
            </div>
            <button
              className="settings-action"
              type="button"
              disabled={busy}
              onClick={() => void chooseDestination()}
            >
              <FolderOpen aria-hidden="true" size={14} />
              Choisir
            </button>
          </div>

          <div className="setting-row">
            <div className="setting-copy">
              <strong>Mode réception</strong>
              <span>
                {settings.receivingEnabled
                  ? "Les demandes entrantes sont activées."
                  : "Les nouvelles demandes sont refusées."}
              </span>
            </div>
            <button
              className={`settings-toggle${settings.receivingEnabled ? " settings-toggle-on" : ""}`}
              type="button"
              role="switch"
              aria-checked={settings.receivingEnabled}
              aria-label="Activer le mode réception"
              disabled={busy}
              onClick={() => void toggleReceiving()}
            >
              {settings.receivingEnabled ? (
                <ToggleRight aria-hidden="true" size={22} />
              ) : (
                <ToggleLeft aria-hidden="true" size={22} />
              )}
              {settings.receivingEnabled ? "Activé" : "En pause"}
            </button>
          </div>

          <div className="setting-row">
            <div className="setting-copy">
              <strong>Accepter automatiquement des appareils approuvés</strong>
              <span>
                Les offres entrantes demandent encore une confirmation manuelle.
              </span>
            </div>
            <button
              className="settings-toggle settings-toggle-unavailable"
              type="button"
              role="switch"
              aria-checked={false}
              aria-label="Accepter automatiquement des appareils approuvés"
              disabled
            >
              <ToggleLeft aria-hidden="true" size={22} />
              À connecter
            </button>
          </div>

          <div className="setting-row">
            <div className="setting-copy">
              <strong>Vérification d’intégrité SHA-256</strong>
              <span>Obligatoire dans le protocole de transfert actuel.</span>
            </div>
            <button
              className="settings-toggle settings-toggle-on"
              type="button"
              role="switch"
              aria-checked={true}
              aria-label="Vérification SHA-256 obligatoire"
              disabled
            >
              <ToggleRight aria-hidden="true" size={22} />
              Toujours active
            </button>
          </div>
        </>
      ) : (
        <p className="settings-message">Les réglages de réception sont indisponibles.</p>
      )}

      {error && (
        <p className="settings-error" role="alert">
          {error}
        </p>
      )}
    </section>
  );
}

export default ReceiveSettingsPanel;
