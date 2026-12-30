export type PlatformId =
  | "macos-arm64"
  | "macos-x64"
  | "windows-x64"
  | "windows-arm64";

export type InstallMode = "none" | "app" | "msix" | "portable";

export interface InstallState {
  installed: boolean;
  mode: InstallMode;
  localVersion: string | null;
  remoteVersion: string | null;
  installPath: string | null;
  isAdmin: boolean;
  requiresAdmin: boolean;
  updateAvailable: boolean;
}

export interface AccountState {
  loggedIn: boolean;
  userId: number | null;
  username: string | null;
  displayName: string | null;
  email: string | null;
  quota: number;
  usedQuota: number;
  quotaPerUnit: number;
  displayInCurrency: boolean;
  tokenName: string;
  hasToken: boolean;
}

export interface ConfigState {
  configured: boolean;
  hasApiKey: boolean;
  baseUrl: string | null;
  hasBackup: boolean;
  connectivityOk: boolean | null;
  connectivityMessage: string | null;
}

export interface RelayStatus {
  systemName: string;
  baseUrl: string;
  emailVerification: boolean;
  turnstileCheck: boolean;
  quotaPerUnit: number;
  displayInCurrency: boolean;
}

export interface AppSnapshot {
  platform: PlatformId;
  install: InstallState;
  account: AccountState;
  config: ConfigState;
  manifestError: string | null;
}

export interface StepProgressEvent {
  step: string;
  status: "running" | "done" | "skipped" | "error";
  message: string;
  progress: number | null;
}

export interface ConnectivityResult {
  ok: boolean;
  statusCode: number | null;
  message: string;
}
