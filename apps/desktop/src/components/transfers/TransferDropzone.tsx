import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { FileUp, Laptop, Monitor, Smartphone } from "lucide-react";
import type { LocalDevice } from "../../types/device";

interface TransferDropzoneProps {
  targetDevice: LocalDevice | null;
  onSendFiles: (paths: string[]) => Promise<void>;
}

function TargetDeviceIcon({ os }: { os: LocalDevice["os"] }) {
  if (os === "windows") {
    return <Monitor aria-hidden="true" size={24} />;
  }
  if (os === "unknown") {
    return <Smartphone aria-hidden="true" size={24} />;
  }
  return <Laptop aria-hidden="true" size={24} />;
}

function TransferDropzone({ targetDevice, onSendFiles }: TransferDropzoneProps) {
  const [isDragging, setIsDragging] = useState(false);
  const [isSending, setIsSending] = useState(false);
  const [selectedFileCount, setSelectedFileCount] = useState(0);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const canSend = Boolean(targetDevice?.trusted && targetDevice.tlsFingerprint);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;

    void getCurrentWindow()
      .onDragDropEvent((event) => {
        switch (event.payload.type) {
          case "enter":
          case "over":
            setIsDragging(true);
            break;
          case "leave":
            setIsDragging(false);
            break;
          case "drop":
            setIsDragging(false);
            setSelectedFileCount(event.payload.paths.length);
            if (event.payload.paths.length > 0) {
              void sendPaths(event.payload.paths);
            }
            break;
        }
      })
      .then((stopListening) => {
        if (disposed) {
          stopListening();
          return;
        }
        unlisten = stopListening;
      })
      .catch((eventError: unknown) => {
        console.error("Failed to listen for native file drops", eventError);
      });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [canSend, isSending, onSendFiles]);

  async function sendPaths(paths: string[]) {
    if (!canSend || paths.length === 0 || isSending) {
      return;
    }
    setError(null);
    setNotice(null);
    setSelectedFileCount(paths.length);
    setIsSending(true);
    try {
      await onSendFiles(paths);
      setNotice(`Envoi de ${paths.length} fichier${paths.length === 1 ? "" : "s"} lancé.`);
    } catch (sendError: unknown) {
      setError(sendError instanceof Error ? sendError.message : String(sendError));
    } finally {
      setIsSending(false);
    }
  }

  async function chooseFiles() {
    try {
      const selection = await open({
        directory: false,
        multiple: true,
        title: "Choisir les fichiers à envoyer",
      });
      if (selection === null) {
        return;
      }
      await sendPaths(Array.isArray(selection) ? selection : [selection]);
    } catch (dialogError: unknown) {
      setError(dialogError instanceof Error ? dialogError.message : String(dialogError));
    }
  }

  return (
    <section
      className={`transfer-dropzone glass-panel${isDragging ? " dropzone-dragging" : ""}`}
      id="transfer-dropzone"
      aria-label="Zone d’envoi de fichiers"
    >
      <div className="dropzone-glow" aria-hidden="true" />
      <div className="dropzone-content">
        <div className="radar-rings" aria-hidden="true">
          <div className="target-device glass-panel">
            <div className="target-icon">
              {targetDevice ? (
                <TargetDeviceIcon os={targetDevice.os} />
              ) : (
                <Laptop aria-hidden="true" size={24} />
              )}
            </div>
            <span className="eyebrow">Appareil cible</span>
            <strong>
              {targetDevice?.displayName ?? "Choisis un appareil"}
            </strong>
            <span className="target-meta">
              {targetDevice
                ? `${targetDevice.ip} · ${targetDevice.port}`
                : "Les appareils détectés apparaîtront ci-dessous"}
            </span>
          </div>
        </div>

        <p className="dropzone-prompt">
          Dépose des fichiers ici ou choisis-les sur ton ordinateur
        </p>
        <button
          className="choose-files-button"
          type="button"
          disabled={!canSend || isSending}
          onClick={() => void chooseFiles()}
        >
          <FileUp aria-hidden="true" size={15} />
          {isSending ? "Préparation de l’envoi…" : "Choisir des fichiers"}
        </button>
        {!canSend && (
          <p className="file-selection-note">
            Sélectionne d’abord un appareil approuvé pour envoyer des fichiers.
          </p>
        )}
        {selectedFileCount > 0 && notice && (
          <p className="file-selection-note" role="status">
            {notice}
          </p>
        )}
        {error && (
          <p className="file-selection-note transfer-error" role="alert">
            {error}
          </p>
        )}
      </div>
    </section>
  );
}

export default TransferDropzone;
