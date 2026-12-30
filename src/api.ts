import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppSnapshot,
  ConnectivityResult,
  RelayStatus,
  StepProgressEvent,
} from "./types";

export const api = {
  getRelayStatus: () => invoke<RelayStatus>("get_relay_status"),
  getAppSnapshot: () => invoke<AppSnapshot>("get_app_snapshot"),
  login: (username: string, password: string) =>
    invoke<AppSnapshot>("login", { username, password }),
  sendEmailCode: (email: string) =>
    invoke<void>("send_email_code", { email }),
  register: (
    username: string,
    password: string,
    email: string,
    verificationCode: string
  ) =>
    invoke<AppSnapshot>("register", {
      username,
      password,
      email,
      verificationCode,
    }),
  logout: () => invoke<void>("logout"),
  redeemCode: (key: string) => invoke<number>("redeem_code", { key }),
  openWebTopup: () => invoke<void>("open_web_topup"),
  installAndConfigureCodex: () =>
    invoke<ConnectivityResult>("install_and_configure_codex"),
  syncApiKeyOnly: () => invoke<ConnectivityResult>("sync_api_key_only"),
  testConnectivity: () => invoke<ConnectivityResult>("test_connectivity"),
  restoreCodexBackup: () => invoke<void>("restore_codex_backup"),
  launchCodex: () => invoke<void>("launch_codex"),
  onInstallProgress: (handler: (event: StepProgressEvent) => void): Promise<UnlistenFn> =>
    listen<StepProgressEvent>("install-progress", (ev) => handler(ev.payload)),
};

export function formatQuota(
  quota: number,
  quotaPerUnit: number,
  displayInCurrency: boolean
): string {
  if (!displayInCurrency || quotaPerUnit <= 0) {
    return `${quota.toLocaleString()} quota`;
  }
  const value = quota / quotaPerUnit;
  return `$${value.toFixed(2)}`;
}

export function platformLabel(platform: string): string {
  switch (platform) {
    case "macos-arm64":
      return "macOS (Apple Silicon)";
    case "macos-x64":
      return "macOS (Intel)";
    case "windows-x64":
      return "Windows (x64)";
    case "windows-arm64":
      return "Windows (ARM64)";
    default:
      return platform;
  }
}
