import { create } from "zustand";
import type { LocalDevice } from "../types/device";

interface DeviceStore {
  devices: LocalDevice[];
  selectedDeviceId: string | null;
  isReceiving: boolean;
  setDevices: (devices: LocalDevice[]) => void;
  addDevice: (device: LocalDevice) => void;
  removeDevice: (deviceId: string) => void;
  selectDevice: (deviceId: string | null) => void;
  setReceiving: (isReceiving: boolean) => void;
}

export const useDeviceStore = create<DeviceStore>((set) => ({
  devices: [],
  selectedDeviceId: null,
  isReceiving: false,
  setDevices: (devices) =>
    set((state) => ({
      devices,
      selectedDeviceId: devices.some(
        (device) => device.id === state.selectedDeviceId,
      )
        ? state.selectedDeviceId
        : null,
    })),
  addDevice: (device) =>
    set((state) => ({
      devices: [
        ...state.devices.filter((existing) => existing.id !== device.id),
        device,
      ],
    })),
  removeDevice: (deviceId) =>
    set((state) => ({
      devices: state.devices.filter((device) => device.id !== deviceId),
      selectedDeviceId:
        state.selectedDeviceId === deviceId ? null : state.selectedDeviceId,
    })),
  selectDevice: (deviceId) =>
    set((state) => ({
      selectedDeviceId:
        deviceId !== null &&
        state.devices.some((device) => device.id === deviceId)
          ? deviceId
          : null,
    })),
  setReceiving: (isReceiving) => set({ isReceiving }),
}));
