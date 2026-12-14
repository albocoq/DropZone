import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import AppHeader, { type AppView } from "./components/layout/AppHeader";
import NearbyDevices from "./components/devices/NearbyDevices";
import PairingModal from "./components/devices/PairingModal";
import TrustedDevices from "./components/devices/TrustedDevices";
import ReceiveSettingsPanel from "./components/settings/ReceiveSettingsPanel";
import RecentTransfers from "./components/transfers/RecentTransfers";
import TransferDropzone from "./components/transfers/TransferDropzone";
import ToastViewport from "./components/ui/ToastViewport";
import { useDiscovery } from "./features/discovery/useDiscovery";
import { useTransferEvents } from "./features/transfers/useTransferEvents";
import { confirmPairing, startPairing } from "./services/pairing";
import { startFileTransfers } from "./services/transfers";
import { useDeviceStore } from "./stores/deviceStore";
import { showToast } from "./stores/toastStore";
import type { LocalDevice, PairingSession } from "./types/device";
import "./App.css";

const PAIRING_REQUEST_EVENT = "security://pairing-request";

interface PairingDialogState {
  device: LocalDevice | null;
  session: PairingSession | null;
  isConnecting: boolean;
  isConfirming: boolean;
  error: string | null;
}

interface QueuedTransferFile {
  id: string;
  path: string;
  name: string;
}

function App() {
  useDiscovery();
  const transferEvents = useTransferEvents();

  const devices = useDeviceStore((state) => state.devices);
  const selectedDeviceId = useDeviceStore((state) => state.selectedDeviceId);
  const trustedDevicesLoaded = useDeviceStore(
    (state) => state.trustedDevicesLoaded,
  );
  const selectDevice = useDeviceStore((state) => state.selectDevice);
  const setDeviceTrusted = useDeviceStore((state) => state.setDeviceTrusted);
  const pairingAttempt = useRef(0);
  const isSendingQueueRef = useRef(false);
  const notifiedTransferIds = useRef(new Set<string>());
  const [activeView, setActiveView] = useState<AppView>("transfers");
  const [pairingDialog, setPairingDialog] =
    useState<PairingDialogState | null>(null);
  const [queuedFiles, setQueuedFiles] = useState<QueuedTransferFile[]>([]);
  const [isSendingQueue, setIsSendingQueue] = useState(false);
  const [transferSources, setTransferSources] = useState<Record<string, string>>(
    {},
  );

  useEffect(() => {
    if (trustedDevicesLoaded && selectedDeviceId === null) {
      const firstTrustedDevice = devices.find((device) => device.trusted);
      if (firstTrustedDevice) {
        selectDevice(firstTrustedDevice.id);
      }
    }
  }, [devices, selectedDeviceId, selectDevice, trustedDevicesLoaded]);

  useEffect(() => {
    for (const transfer of transferEvents.transfers) {
      if (
        transfer.status !== "completed" &&
        transfer.status !== "failed" &&
        transfer.status !== "rejected"
      ) {
        continue;
      }
      if (notifiedTransferIds.current.has(transfer.transferId)) {
        continue;
      }

      notifiedTransferIds.current.add(transfer.transferId);
      showToast({
        kind: transfer.status === "completed" ? "success" : "error",
        title:
          transfer.status === "completed"
            ? "Transfert terminé"
            : transfer.status === "rejected"
              ? "Transfert refusé"
              : "Échec du transfert",
        description: transfer.fileName,
      });
    }
  }, [transferEvents.transfers]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;

    void listen<PairingSession>(PAIRING_REQUEST_EVENT, ({ payload }) => {
      const device =
        useDeviceStore
          .getState()
          .devices.find((candidate) => candidate.id === payload.deviceId) ??
        null;

      setPairingDialog((current) =>
        current ??
        {
          device,
          session: payload,
          isConnecting: false,
          isConfirming: false,
          error: null,
        },
      );
    })
      .then((stopListening) => {
        if (disposed) {
          stopListening();
          return;
        }
        unlisten = stopListening;
      })
      .catch((error: unknown) => {
        console.error("Failed to listen for incoming pairing requests", error);
      });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const handleSelectDevice = useCallback(
    (deviceId: string | null) => {
      if (deviceId === null) {
        selectDevice(null);
        return;
      }

      const device = devices.find((candidate) => candidate.id === deviceId);
      if (!device) {
        return;
      }

      if (device.trusted) {
        selectDevice(device.id);
        return;
      }

      const attempt = ++pairingAttempt.current;
      setPairingDialog({
        device,
        session: null,
        isConnecting: true,
        isConfirming: false,
        error: null,
      });
      void startPairing(device.ip, device.port)
        .then((session) => {
          if (pairingAttempt.current === attempt) {
            setPairingDialog({
              device,
              session,
              isConnecting: false,
              isConfirming: false,
              error: null,
            });
          }
        })
        .catch((error: unknown) => {
          if (pairingAttempt.current === attempt) {
            setPairingDialog((current) =>
              current
                ? {
                    ...current,
                    isConnecting: false,
                    error:
                      error instanceof Error ? error.message : String(error),
                  }
                : null,
            );
          }
        });
    },
    [devices, selectDevice],
  );

  const handleCancelPairing = useCallback(() => {
    pairingAttempt.current += 1;
    setPairingDialog(null);
  }, []);

  const handleConfirmPairing = useCallback(async () => {
    if (!pairingDialog?.session) {
      return;
    }
    const { session } = pairingDialog;
    setPairingDialog((current) =>
      current ? { ...current, isConfirming: true, error: null } : null,
    );

    try {
      await confirmPairing(session.deviceId, session.verificationCode);
      setDeviceTrusted(session.deviceId, true);
      showToast({
        kind: "success",
        title: "Appareil approuvé",
        description: session.deviceName,
      });
      if (
        useDeviceStore
          .getState()
          .devices.some((device) => device.id === session.deviceId)
      ) {
        selectDevice(session.deviceId);
      }
      setPairingDialog(null);
    } catch (error: unknown) {
      setPairingDialog((current) =>
        current
          ? {
              ...current,
              isConfirming: false,
              error: error instanceof Error ? error.message : String(error),
            }
          : null,
      );
    }
  }, [pairingDialog, selectDevice, setDeviceTrusted]);

  const selectedDevice =
    devices.find((device) => device.id === selectedDeviceId) ?? null;

  const handleQueueFiles = useCallback((paths: string[]) => {
    const additions = paths.map((path) => ({
      id: crypto.randomUUID(),
      path,
      name: path.split(/[\\/]/).pop() || path,
    }));
    setQueuedFiles((current) => [...current, ...additions]);
    showToast({
      kind: "info",
      title: "Fichiers ajoutés à la file",
      description: `${additions.length} fichier${additions.length === 1 ? "" : "s"} en attente.`,
    });
  }, []);

  const handleRemoveQueuedFile = useCallback((fileId: string) => {
    setQueuedFiles((current) => current.filter((file) => file.id !== fileId));
  }, []);

  const handleSendQueuedFiles = useCallback(async () => {
    if (isSendingQueueRef.current) {
      return;
    }
    if (!selectedDevice?.trusted || !selectedDevice.tlsFingerprint) {
      showToast({
        kind: "error",
        title: "Choisis une cible approuvée",
        description: "Sélectionne un appareil approuvé avant l’envoi.",
      });
      return;
    }
    if (queuedFiles.length === 0) {
      return;
    }

    isSendingQueueRef.current = true;
    setIsSendingQueue(true);
    const batch = [...queuedFiles];
    try {
      const transferIds = await startFileTransfers(
        selectedDevice.id,
        batch.map((file) => file.path),
      );
      if (transferIds.length !== batch.length) {
        throw new Error("Le nombre de transferts lancés ne correspond pas à la file.");
      }
      setTransferSources((current) => {
        const next = { ...current };
        transferIds.forEach((transferId, index) => {
          next[transferId] = batch[index].path;
        });
        return next;
      });
      const sentFileIds = new Set(batch.map((file) => file.id));
      setQueuedFiles((current) =>
        current.filter((file) => !sentFileIds.has(file.id)),
      );
      showToast({
        kind: "success",
        title: "Envoi lancé",
        description: `${batch.length} fichier${batch.length === 1 ? "" : "s"} vers ${selectedDevice.displayName}.`,
      });
    } catch (error: unknown) {
      showToast({
        kind: "error",
        title: "Envoi non lancé",
        description: error instanceof Error ? error.message : String(error),
      });
    } finally {
      isSendingQueueRef.current = false;
      setIsSendingQueue(false);
    }
  }, [queuedFiles, selectedDevice]);

  const handleRetryTransfer = useCallback(
    async (transferId: string) => {
      const sourcePath = transferSources[transferId];
      if (!sourcePath) {
        throw new Error("Le fichier source de ce transfert n’est plus disponible.");
      }
      if (!selectedDevice?.trusted || !selectedDevice.tlsFingerprint) {
        throw new Error("Sélectionne un appareil approuvé avant de relancer l’envoi.");
      }

      const [newTransferId] = await startFileTransfers(selectedDevice.id, [
        sourcePath,
      ]);
      if (!newTransferId) {
        throw new Error("Le transfert n’a pas été lancé.");
      }
      setTransferSources((current) => ({
        ...current,
        [newTransferId]: sourcePath,
      }));
      showToast({
        kind: "success",
        title: "Envoi relancé",
        description: `Vers ${selectedDevice.displayName}.`,
      });
    },
    [selectedDevice, transferSources],
  );

  const canRetryTransfers = Boolean(
    selectedDevice?.trusted && selectedDevice.tlsFingerprint,
  );

  return (
    <main className="app-shell">
      <AppHeader activeView={activeView} onNavigate={setActiveView} />
      <div className="app-content">
        {activeView === "transfers" && (
          <>
            <TransferDropzone
              targetDevice={selectedDevice}
              queuedFiles={queuedFiles}
              isSendingQueuedFiles={isSendingQueue}
              onQueueFiles={handleQueueFiles}
              onRemoveQueuedFile={handleRemoveQueuedFile}
              onSendQueuedFiles={() => void handleSendQueuedFiles()}
            />
            <NearbyDevices
              devices={devices}
              selectedDeviceId={selectedDeviceId}
              onSelectDevice={handleSelectDevice}
            />
            <RecentTransfers
              transfers={transferEvents.transfers}
              incomingOffers={transferEvents.offers}
              onAccept={transferEvents.accept}
              onReject={transferEvents.reject}
              retryableTransferIds={Object.keys(transferSources)}
              canRetryTransfers={canRetryTransfers}
              retryTargetName={
                canRetryTransfers ? selectedDevice?.displayName ?? null : null
              }
              onRetryTransfer={handleRetryTransfer}
            />
          </>
        )}
        {activeView === "devices" && (
          <>
            <TrustedDevices />
            <NearbyDevices
              devices={devices}
              selectedDeviceId={selectedDeviceId}
              onSelectDevice={handleSelectDevice}
            />
            <ReceiveSettingsPanel />
          </>
        )}
      </div>
      {pairingDialog && (
        <PairingModal
          device={pairingDialog.device}
          session={pairingDialog.session}
          isConnecting={pairingDialog.isConnecting}
          isConfirming={pairingDialog.isConfirming}
          error={pairingDialog.error}
          onConfirm={() => void handleConfirmPairing()}
          onCancel={handleCancelPairing}
        />
      )}
      <ToastViewport />
    </main>
  );
}

export default App;
