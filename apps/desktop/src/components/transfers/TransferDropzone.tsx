import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { FileUp, Laptop, Monitor, Smartphone, X } from "lucide-react";
import type { LocalDevice } from "../../types/device";
import transferFileIcon from "../../assets/transfer-file.svg";

interface TransferDropzoneProps {
  targetDevice: LocalDevice | null;
  queuedFiles: Array<{ id: string; name: string }>;
  isSendingQueuedFiles: boolean;
  onQueueFiles: (paths: string[]) => void;
  onRemoveQueuedFile: (id: string) => void;
  onSendQueuedFiles: () => void;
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

function TransferDropzone({
  targetDevice,
  queuedFiles,
  isSendingQueuedFiles,
  onQueueFiles,
  onRemoveQueuedFile,
  onSendQueuedFiles,
}: TransferDropzoneProps) {
  const [isDragging, setIsDragging] = useState(false);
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
            if (event.payload.paths.length > 0) {
              setError(null);
              onQueueFiles(event.payload.paths);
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
  }, [onQueueFiles]);

  function queuePaths(paths: string[]) {
    if (paths.length === 0) {
      return;
    }
    setError(null);
    onQueueFiles(paths);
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
      queuePaths(Array.isArray(selection) ? selection : [selection]);
    } catch (dialogError: unknown) {
      setError(dialogError instanceof Error ? dialogError.message : String(dialogError));
    }
  }

  return (
    <section
      className={`transfer-dropzone glass-panel${isDragging ? " dropzone-dragging" : ""}`}
      id="transfer-dropzone"
      aria-label="Zone d’envoi de fichiers"
      aria-busy={isSendingQueuedFiles}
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
              {targetDevice?.displayName ?? "Aucune cible sélectionnée"}
            </strong>
            <span className="target-meta">
              {targetDevice
                ? `${targetDevice.ip} · ${targetDevice.port}`
                : "Ajoute des fichiers, puis choisis un appareil approuvé"}
            </span>
          </div>
        </div>

        <p className="dropzone-prompt">
          Dépose des fichiers ici ou ajoute-les à la file d’attente
        </p>
        <button
          className="choose-files-button"
          type="button"
          disabled={isSendingQueuedFiles}
          onClick={() => void chooseFiles()}
        >
          <FileUp aria-hidden="true" size={15} />
          Choisir des fichiers
        </button>
        {queuedFiles.length > 0 && (
          <div className="pending-file-queue">
            <div className="pending-file-queue-heading">
              <strong>En attente</strong>
              <span>{queuedFiles.length}</span>
            </div>
            <ul className="transfer-queue" aria-label="Fichiers en attente">
              {queuedFiles.map((file) => (
                <li className="transfer-queue-item" key={file.id}>
                  <span className="transfer-queue-file">
                    <img src={transferFileIcon} alt="" />
                    <span>
                      <strong title={file.name}>{file.name}</strong>
                      <small>À préparer</small>
                    </span>
                  </span>
                  <button
                    className="queue-remove-button"
                    type="button"
                    disabled={isSendingQueuedFiles}
                    aria-label={`Retirer ${file.name} de la file`}
                    onClick={() => onRemoveQueuedFile(file.id)}
                  >
                    <X aria-hidden="true" size={14} />
                  </button>
                </li>
              ))}
            </ul>
          </div>
        )}
        {queuedFiles.length > 0 && (
          <div className="queued-send-actions">
            <p className="file-selection-note">
              {canSend
                ? `Les fichiers seront envoyés à ${targetDevice?.displayName}.`
                : "Sélectionne un appareil approuvé ci-dessous pour lancer l’envoi."}
            </p>
            <button
              className="choose-files-button queued-send-button"
              type="button"
              disabled={!canSend || isSendingQueuedFiles}
              onClick={onSendQueuedFiles}
            >
              <FileUp aria-hidden="true" size={15} />
              {isSendingQueuedFiles ? "Préparation de l’envoi…" : "Envoyer"}
            </button>
          </div>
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
