import { useEffect, useState, type FormEvent } from "react";
import {
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  ExternalLink,
  Loader2,
  LogOut,
  Play,
  RefreshCw,
  RotateCcw,
  Wrench,
  XCircle,
} from "lucide-react";
import { api, formatQuota, platformLabel } from "../api";
import type {
  AppSnapshot,
  ConnectivityResult,
  StepProgressEvent,
} from "../types";

interface DashboardViewProps {
  snapshot: AppSnapshot;
  onRefresh: () => Promise<void>;
  onLogout: () => Promise<void>;
}

const STEP_LABELS: { key: string; label: string }[] = [
  { key: "manifest", label: "获取版本清单" },
  { key: "download", label: "下载并校验安装包" },
  { key: "install", label: "安装或更新 Codex" },
  { key: "token", label: "同步专用 API Key" },
  { key: "config", label: "原子写入本地配置" },
  { key: "verify", label: "中转站连通性自检" },
];

export function DashboardView({
  snapshot,
  onRefresh,
  onLogout,
}: DashboardViewProps) {
  const [busy, setBusy] = useState(false);
  const [steps, setSteps] = useState<Record<string, StepProgressEvent>>({});
  const [redeemInput, setRedeemInput] = useState("");
  const [redeeming, setRedeeming] = useState(false);
  const [feedback, setFeedback] = useState<{
    kind: "ok" | "err";
    text: string;
  } | null>(null);
  const [diagOpen, setDiagOpen] = useState(false);
  const [connectivity, setConnectivity] = useState<ConnectivityResult | null>(
    null
  );

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    api
      .onInstallProgress((ev) => {
        setSteps((prev) => ({ ...prev, [ev.step]: ev }));
      })
      .then((fn) => {
        unlisten = fn;
      });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  const { install, account, config, platform } = snapshot;

  const primaryLabel = !install.installed
    ? "一键安装并配置 Codex"
    : install.updateAvailable
      ? `一键更新 Codex (${install.remoteVersion})`
      : !config.configured
        ? "一键写入中转配置"
        : "启动 Codex";

  async function handlePrimaryAction() {
    setFeedback(null);
    if (install.installed && !install.updateAvailable && config.configured) {
      try {
        await api.launchCodex();
        setFeedback({ kind: "ok", text: "已发起启动 Codex" });
      } catch (err) {
        setFeedback({ kind: "err", text: String(err) });
      }
      return;
    }

    setBusy(true);
    setSteps({});
    try {
      const result = await api.installAndConfigureCodex();
      setConnectivity(result);
      setFeedback({
        kind: result.ok ? "ok" : "err",
        text: result.message,
      });
      await onRefresh();
    } catch (err) {
      setFeedback({ kind: "err", text: String(err) });
    } finally {
      setBusy(false);
    }
  }

  async function handleRedeem(e: FormEvent) {
    e.preventDefault();
    if (!redeemInput.trim()) return;
    setRedeeming(true);
    setFeedback(null);
    try {
      const added = await api.redeemCode(redeemInput.trim());
      setRedeemInput("");
      setFeedback({
        kind: "ok",
        text: `兑换成功，增加额度 ${formatQuota(
          added,
          account.quotaPerUnit,
          account.displayInCurrency
        )}`,
      });
      await onRefresh();
    } catch (err) {
      setFeedback({ kind: "err", text: String(err) });
    } finally {
      setRedeeming(false);
    }
  }

  async function handleWebTopup() {
    try {
      await api.openWebTopup();
    } catch (err) {
      setFeedback({ kind: "err", text: String(err) });
    }
  }

  async function handleSyncKey() {
    setBusy(true);
    setFeedback(null);
    try {
      const res = await api.syncApiKeyOnly();
      setConnectivity(res);
      setFeedback({ kind: res.ok ? "ok" : "err", text: res.message });
      await onRefresh();
    } catch (err) {
      setFeedback({ kind: "err", text: String(err) });
    } finally {
      setBusy(false);
    }
  }

  async function handleTestConnectivity() {
    setBusy(true);
    setFeedback(null);
    try {
      const res = await api.testConnectivity();
      setConnectivity(res);
      setFeedback({ kind: res.ok ? "ok" : "err", text: res.message });
    } catch (err) {
      setFeedback({ kind: "err", text: String(err) });
    } finally {
      setBusy(false);
    }
  }

  async function handleRestoreBackup() {
    setBusy(true);
    setFeedback(null);
    try {
      await api.restoreCodexBackup();
      setFeedback({ kind: "ok", text: "已恢复原有 Codex 配置备份" });
      await onRefresh();
    } catch (err) {
      setFeedback({ kind: "err", text: String(err) });
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="min-h-screen bg-slate-50 px-6 py-6 text-slate-900">
      <div className="mx-auto max-w-3xl space-y-5">
        {/* Account header */}
        <header className="flex flex-wrap items-center justify-between gap-4 rounded-2xl border border-slate-200 bg-white p-5 shadow-xs">
          <div>
            <div className="flex items-center gap-2.5">
              <h1 className="text-lg font-semibold text-slate-900">
                {account.username || "已登录"}
              </h1>
              <span className="rounded-full border border-slate-200 bg-slate-100 px-2.5 py-0.5 text-[11px] font-medium text-slate-600">
                {platformLabel(platform)}
              </span>
            </div>
            <p className="mt-1 text-xs text-slate-500">
              余额{" "}
              <span className="font-semibold text-emerald-600">
                {formatQuota(
                  account.quota,
                  account.quotaPerUnit,
                  account.displayInCurrency
                )}
              </span>
              <span className="mx-2 text-slate-300">|</span>
              已用{" "}
              {formatQuota(
                account.usedQuota,
                account.quotaPerUnit,
                account.displayInCurrency
              )}
            </p>
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={handleWebTopup}
              className="flex items-center gap-1.5 rounded-lg border border-blue-200 bg-blue-50 px-3 py-1.5 text-xs font-medium text-blue-700 hover:bg-blue-100"
            >
              <ExternalLink className="h-3.5 w-3.5" />
              在线充值
            </button>
            <button
              type="button"
              onClick={() => onRefresh()}
              title="刷新状态"
              className="rounded-lg border border-slate-200 bg-white p-1.5 text-slate-600 hover:bg-slate-100"
            >
              <RefreshCw className="h-4 w-4" />
            </button>
            <button
              type="button"
              onClick={() => onLogout()}
              title="退出登录"
              className="rounded-lg border border-slate-200 bg-white p-1.5 text-slate-600 hover:bg-slate-100"
            >
              <LogOut className="h-4 w-4" />
            </button>
          </div>
        </header>

        {/* Redemption code bar */}
        <form
          onSubmit={handleRedeem}
          className="flex flex-wrap items-center gap-2 rounded-xl border border-slate-200 bg-white p-3.5 shadow-xs"
        >
          <input
            type="text"
            value={redeemInput}
            onChange={(e) => setRedeemInput(e.target.value)}
            placeholder="输入兑换码快速充值"
            className="min-w-[200px] flex-1 rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-sm text-slate-900 placeholder:text-slate-400 outline-none focus:border-blue-500 focus:ring-2 focus:ring-blue-500/15"
          />
          <button
            type="submit"
            disabled={redeeming || !redeemInput.trim()}
            className="rounded-lg bg-slate-900 px-4 py-1.5 text-xs font-medium text-white hover:bg-slate-800 disabled:opacity-40"
          >
            {redeeming ? "兑换中..." : "兑换"}
          </button>
        </form>

        {/* Primary status-driven action card */}
        <section className="rounded-2xl border border-slate-200 bg-white p-6 shadow-xs">
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
            <div className="rounded-xl border border-slate-200 bg-slate-50 p-3.5">
              <div className="text-[11px] text-slate-500">Codex 安装状态</div>
              <div className="mt-1 text-sm font-medium text-slate-900">
                {install.installed
                  ? `${install.localVersion || "已安装"} (${install.mode})`
                  : "未安装"}
              </div>
              <div className="mt-0.5 text-[11px] text-slate-400">
                最新 {install.remoteVersion || "待获取"}
              </div>
            </div>

            <div className="rounded-xl border border-slate-200 bg-slate-50 p-3.5">
              <div className="text-[11px] text-slate-500">中转站配置</div>
              <div className="mt-1 text-sm font-medium text-slate-900">
                {config.configured ? "已配置 xygate" : "待配置"}
              </div>
              <div className="mt-0.5 truncate text-[11px] text-slate-400">
                {config.baseUrl || "https://xygate.xyz/v1"}
              </div>
            </div>

            <div className="rounded-xl border border-slate-200 bg-slate-50 p-3.5">
              <div className="text-[11px] text-slate-500">连通性状态</div>
              <div className="mt-1 text-sm font-medium text-slate-900">
                {connectivity
                  ? connectivity.ok
                    ? "可用"
                    : "异常"
                  : config.configured
                    ? "待检测"
                    : "未就绪"}
              </div>
              <div className="mt-0.5 text-[11px] text-slate-400">
                令牌 {account.hasToken ? account.tokenName : "安装时自动创建"}
              </div>
            </div>
          </div>

          {snapshot.manifestError && (
            <div className="mt-4 rounded-lg border border-amber-200 bg-amber-50 px-3 py-2 text-xs text-amber-800">
              拉取远程版本清单失败。{snapshot.manifestError}
            </div>
          )}

          {install.requiresAdmin && !install.isAdmin && (
            <div className="mt-4 rounded-lg border border-sky-200 bg-sky-50 px-3 py-2 text-xs text-sky-800">
              当前 Windows 账号非管理员权限，安装器将自动采用便携解包模式并生成启动器。
            </div>
          )}

          <div className="mt-5 flex items-center gap-3">
            <button
              type="button"
              disabled={busy}
              onClick={handlePrimaryAction}
              className="flex flex-1 items-center justify-center gap-2 rounded-xl bg-blue-600 px-5 py-3 text-sm font-semibold text-white shadow-xs transition hover:bg-blue-500 disabled:opacity-60"
            >
              {busy ? (
                <Loader2 className="h-4 w-4 animate-spin" />
              ) : install.installed &&
                !install.updateAvailable &&
                config.configured ? (
                <Play className="h-4 w-4" />
              ) : null}
              {primaryLabel}
            </button>
          </div>

          {feedback && (
            <div
              className={`mt-4 rounded-lg border px-3 py-2 text-xs ${
                feedback.kind === "ok"
                  ? "border-emerald-200 bg-emerald-50 text-emerald-700"
                  : "border-rose-200 bg-rose-50 text-rose-700"
              }`}
            >
              {feedback.text}
            </div>
          )}

          {Object.keys(steps).length > 0 && (
            <ul className="mt-5 space-y-2 border-t border-slate-200 pt-4">
              {STEP_LABELS.map(({ key, label }) => {
                const ev = steps[key];
                const status = ev?.status;
                return (
                  <li
                    key={key}
                    className="flex items-center justify-between text-xs"
                  >
                    <div className="flex items-center gap-2">
                      {status === "running" && (
                        <Loader2 className="h-3.5 w-3.5 animate-spin text-blue-600" />
                      )}
                      {status === "done" && (
                        <CheckCircle2 className="h-3.5 w-3.5 text-emerald-600" />
                      )}
                      {status === "error" && (
                        <XCircle className="h-3.5 w-3.5 text-rose-600" />
                      )}
                      {status === "skipped" && (
                        <CheckCircle2 className="h-3.5 w-3.5 text-slate-400" />
                      )}
                      {!status && (
                        <span className="h-3.5 w-3.5 rounded-full border border-slate-300" />
                      )}
                      <span
                        className={
                          status === "running"
                            ? "font-medium text-slate-900"
                            : "text-slate-700"
                        }
                      >
                        {label}
                      </span>
                    </div>
                    <span className="max-w-[52%] truncate text-[11px] text-slate-500">
                      {ev?.message || ""}
                    </span>
                  </li>
                );
              })}
            </ul>
          )}
        </section>

        {/* Collapsible diagnostics */}
        <section className="rounded-xl border border-slate-200 bg-white shadow-xs">
          <button
            type="button"
            onClick={() => setDiagOpen((v) => !v)}
            className="flex w-full items-center justify-between px-4 py-3 text-xs font-medium text-slate-700 hover:text-slate-900"
          >
            <span className="flex items-center gap-2">
              <Wrench className="h-3.5 w-3.5" />
              诊断与配置工具
            </span>
            {diagOpen ? (
              <ChevronUp className="h-4 w-4" />
            ) : (
              <ChevronDown className="h-4 w-4" />
            )}
          </button>

          {diagOpen && (
            <div className="flex flex-wrap gap-2 border-t border-slate-200 px-4 py-3">
              <button
                type="button"
                disabled={busy}
                onClick={handleSyncKey}
                className="rounded-lg border border-slate-200 bg-slate-50 px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-50"
              >
                重新同步 API Key
              </button>
              <button
                type="button"
                disabled={busy || !config.hasApiKey}
                onClick={handleTestConnectivity}
                className="rounded-lg border border-slate-200 bg-slate-50 px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-50"
              >
                测试连通性
              </button>
              <button
                type="button"
                disabled={busy || !config.hasBackup}
                onClick={handleRestoreBackup}
                className="flex items-center gap-1 rounded-lg border border-slate-200 bg-slate-50 px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-50"
              >
                <RotateCcw className="h-3 w-3" />
                恢复原配置备份
              </button>
            </div>
          )}
        </section>
      </div>
    </div>
  );
}
