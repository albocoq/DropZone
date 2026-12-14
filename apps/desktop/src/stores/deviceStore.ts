import { create } from "zustand";
import type { LocalDevice } from "../types/device";

interface DeviceStore {
  devices: LocalDevice[];
  selectedDeviceId: string | null;
  trustedDeviceIds: string[];
  trustedDevicesLoaded: boolean;
  isReceiving: boolean;
  setDevices: (devices: LocalDevice[]) => void;
  setTrustedDeviceIds: (deviceIds: string[]) => void;
  setDeviceTrusted: (deviceId: string, trusted: boolean) => void;
  addDevice: (device: LocalDevice) => void;
  removeDevice: (deviceId: string) => void;
  selectDevice: (deviceId: string | null) => void;
  setReceiving: (isReceiving: boolean) => void;
}

export const useDeviceStore = create<DeviceStore>((set) => ({
  devices: [],
  selectedDeviceId: null,
  trustedDeviceIds: [],
  trustedDevicesLoaded: false,
  isReceiving: false,
  setDevices: (devices) =>
    set((state) => ({
      devices: devices.map((device) => ({
        ...device,
        trusted: state.trustedDeviceIds.includes(device.id),
      })),
      selectedDeviceId: devices.some(
        (device) => device.id === state.selectedDeviceId,
      )
        ? state.selectedDeviceId
        : null,
    })),
  setTrustedDeviceIds: (deviceIds) =>
    set((state) => {
      const trustedDeviceIds = [...new Set(deviceIds)];
      return {
        trustedDeviceIds,
        trustedDevicesLoaded: true,
        devices: state.devices.map((device) => ({
          ...device,
          trusted: trustedDeviceIds.includes(device.id),
        })),
      };
    }),
  setDeviceTrusted: (deviceId, trusted) =>
    set((state) => {
      const trustedDeviceIds = trusted
        ? [...new Set([...state.trustedDeviceIds, deviceId])]
        : state.trustedDeviceIds.filter((id) => id !== deviceId);
      return {
        trustedDeviceIds,
        devices: state.devices.map((device) =>
          device.id === deviceId ? { ...device, trusted } : device,
        ),
      };
    }),
  addDevice: (device) =>
    set((state) => ({
      devices: [
        ...state.devices.filter((existing) => existing.id !== device.id),
        {
          ...device,
          trusted: state.trustedDeviceIds.includes(device.id),
        },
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
