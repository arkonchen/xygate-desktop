import { useCallback, useEffect, useState } from "react";
import { Loader2 } from "lucide-react";
import { api } from "./api";
import { DashboardView } from "./components/DashboardView";
import { LoginView } from "./components/LoginView";
import type { AppSnapshot, RelayStatus } from "./types";

export default function App() {
  const [loading, setLoading] = useState(true);
  const [relayStatus, setRelayStatus] = useState<RelayStatus | null>(null);
  const [snapshot, setSnapshot] = useState<AppSnapshot | null>(null);
  const [initError, setInitError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      const [statusRes, snapRes] = await Promise.allSettled([
        api.getRelayStatus(),
        api.getAppSnapshot(),
      ]);
      if (statusRes.status === "fulfilled") {
        setRelayStatus(statusRes.value);
      }
      if (snapRes.status === "fulfilled") {
        setSnapshot(snapRes.value);
        setInitError(null);
      } else {
        setInitError(String(snapRes.reason));
      }
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
    const onFocus = () => {
      void refresh();
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [refresh]);

  async function handleLogout() {
    await api.logout();
    await refresh();
  }

  if (loading) {
    return (
      <div className="flex min-h-screen items-center justify-center bg-slate-50 text-slate-600">
        <Loader2 className="mr-2 h-5 w-5 animate-spin text-blue-600" />
        <span className="text-sm">正在检测本机环境与中转站状态...</span>
      </div>
    );
  }

  if (initError || !snapshot) {
    return (
      <div className="flex min-h-screen flex-col items-center justify-center gap-4 bg-slate-50 px-6 text-center text-slate-700">
        <p className="text-sm text-rose-600">
          初始化失败。{initError || "未知错误"}
        </p>
        <button
          type="button"
          onClick={() => {
            setLoading(true);
            void refresh();
          }}
          className="rounded-lg bg-blue-600 px-4 py-2 text-xs font-medium text-white shadow-xs hover:bg-blue-500"
        >
          重试
        </button>
      </div>
    );
  }

  if (!snapshot.account.loggedIn) {
    return (
      <LoginView
        platform={snapshot.platform}
        relayStatus={relayStatus}
        onAuthenticated={(next) => setSnapshot(next)}
      />
    );
  }

  return (
    <DashboardView
      snapshot={snapshot}
      onRefresh={refresh}
      onLogout={handleLogout}
    />
  );
}
