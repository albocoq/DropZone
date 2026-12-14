import { useRef, useState } from "react";
import { FileUp, Laptop, Monitor, Smartphone } from "lucide-react";
import type { LocalDevice } from "../../types/device";

interface TransferDropzoneProps {
  targetDevice: LocalDevice | null;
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

function TransferDropzone({ targetDevice }: TransferDropzoneProps) {
  const fileInput = useRef<HTMLInputElement>(null);
  const [isDragging, setIsDragging] = useState(false);
  const [selectedFileCount, setSelectedFileCount] = useState(0);

  function recordFiles(files: FileList | null) {
    setSelectedFileCount(files?.length ?? 0);
  }

  return (
    <section
      className={`transfer-dropzone glass-panel${isDragging ? " dropzone-dragging" : ""}`}
      id="transfer-dropzone"
      aria-label="Zone de sélection de fichiers"
      onDragOver={(event) => {
        event.preventDefault();
        setIsDragging(true);
      }}
      onDragLeave={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget as Node | null)) {
          setIsDragging(false);
        }
      }}
      onDrop={(event) => {
        event.preventDefault();
        setIsDragging(false);
        recordFiles(event.dataTransfer.files);
      }}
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
        <input
          accept="*/*"
          aria-hidden="true"
          className="visually-hidden"
          multiple
          onChange={(event) => recordFiles(event.currentTarget.files)}
          ref={fileInput}
          tabIndex={-1}
          type="file"
        />
        <button
          className="choose-files-button"
          type="button"
          onClick={() => fileInput.current?.click()}
        >
          <FileUp aria-hidden="true" size={15} />
          Choisir des fichiers
        </button>
        {selectedFileCount > 0 && (
          <p className="file-selection-note" role="status">
            {selectedFileCount} fichier{selectedFileCount === 1 ? "" : "s"}{" "}
            sélectionné{selectedFileCount === 1 ? "" : "s"} · l’envoi n’est pas
            encore disponible
          </p>
        )}
      </div>
    </section>
  );
}

export default TransferDropzone;
