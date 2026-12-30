import { useState, type FormEvent } from "react";
import { AlertTriangle, Loader2, ShieldCheck } from "lucide-react";
import { api, platformLabel } from "../api";
import type { AppSnapshot, PlatformId, RelayStatus } from "../types";

interface LoginViewProps {
  platform: PlatformId;
  relayStatus: RelayStatus | null;
  onAuthenticated: (snapshot: AppSnapshot) => void;
}

export function LoginView({
  platform,
  relayStatus,
  onAuthenticated,
}: LoginViewProps) {
  const [mode, setMode] = useState<"login" | "register">("login");
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [email, setEmail] = useState("");
  const [verificationCode, setVerificationCode] = useState("");
  const [codeSent, setCodeSent] = useState(false);
  const [sendingCode, setSendingCode] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const requireEmail = relayStatus?.emailVerification ?? false;
  const turnstileEnabled = relayStatus?.turnstileCheck ?? false;

  async function handleSendCode() {
    setError(null);
    setNotice(null);
    if (!email.trim()) {
      setError("请先填写邮箱地址");
      return;
    }
    setSendingCode(true);
    try {
      await api.sendEmailCode(email.trim());
      setCodeSent(true);
      setNotice("验证码已发送，请查收邮箱");
    } catch (err) {
      setError(String(err));
    } finally {
      setSendingCode(false);
    }
  }

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    setError(null);
    setNotice(null);

    if (!username.trim() || !password) {
      setError("请输入用户名和密码");
      return;
    }
    if (mode === "register") {
      if (username.trim().length > 20) {
        setError("用户名长度不能超过 20 个字符");
        return;
      }
      if (password.length < 8) {
        setError("密码长度至少为 8 位");
        return;
      }
      if (requireEmail && (!email.trim() || !verificationCode.trim())) {
        setError("站点已开启邮箱验证，请填写邮箱和验证码");
        return;
      }
    }

    setSubmitting(true);
    try {
      const snapshot =
        mode === "login"
          ? await api.login(username.trim(), password)
          : await api.register(
              username.trim(),
              password,
              email.trim(),
              verificationCode.trim()
            );
      onAuthenticated(snapshot);
    } catch (err) {
      setError(String(err));
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <div className="flex min-h-screen items-center justify-center bg-slate-950 px-6 py-10">
      <div className="w-full max-w-md rounded-2xl border border-slate-800 bg-slate-900/80 p-8 shadow-2xl">
        <div className="mb-6 flex items-center justify-between">
          <div>
            <h1 className="text-xl font-semibold text-white">
              {relayStatus?.systemName || "xygate"} Desktop
            </h1>
            <p className="mt-1 text-xs text-slate-400">
              一键安装 Codex 并自动配置中转站与 API Key
            </p>
          </div>
          <span className="rounded-full border border-slate-700 bg-slate-800/80 px-2.5 py-1 text-[11px] font-medium text-slate-300">
            {platformLabel(platform)}
          </span>
        </div>

        <div className="mb-5 grid grid-cols-2 rounded-lg bg-slate-950 p-1">
          <button
            type="button"
            onClick={() => {
              setMode("login");
              setError(null);
            }}
            className={`rounded-md py-1.5 text-sm font-medium transition ${
              mode === "login"
                ? "bg-blue-600 text-white"
                : "text-slate-400 hover:text-slate-200"
            }`}
          >
            登录
          </button>
          <button
            type="button"
            onClick={() => {
              setMode("register");
              setError(null);
            }}
            className={`rounded-md py-1.5 text-sm font-medium transition ${
              mode === "register"
                ? "bg-blue-600 text-white"
                : "text-slate-400 hover:text-slate-200"
            }`}
          >
            注册
          </button>
        </div>

        {turnstileEnabled && (
          <div className="mb-4 flex items-start gap-2 rounded-lg border border-amber-500/30 bg-amber-500/10 p-3 text-xs text-amber-200">
            <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" />
            <span>
              中转站当前启用了 Turnstile 人机校验，直连登录或注册可能被拦截。如遇失败，请先在后台关闭对应接口的 Turnstile 校验。
            </span>
          </div>
        )}

        <form onSubmit={handleSubmit} className="space-y-4">
          <div>
            <label className="mb-1.5 block text-xs font-medium text-slate-300">
              用户名
            </label>
            <input
              type="text"
              value={username}
              onChange={(e) => setUsername(e.target.value)}
              placeholder={mode === "register" ? "最多 20 个字符" : "输入用户名"}
              autoComplete="username"
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white outline-none focus:border-blue-500"
            />
          </div>

          <div>
            <label className="mb-1.5 block text-xs font-medium text-slate-300">
              密码
            </label>
            <input
              type="password"
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              placeholder={mode === "register" ? "至少 8 位" : "输入密码"}
              autoComplete={
                mode === "login" ? "current-password" : "new-password"
              }
              className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white outline-none focus:border-blue-500"
            />
          </div>

          {mode === "register" && requireEmail && (
            <>
              <div>
                <label className="mb-1.5 block text-xs font-medium text-slate-300">
                  邮箱地址
                </label>
                <div className="flex gap-2">
                  <input
                    type="email"
                    value={email}
                    onChange={(e) => setEmail(e.target.value)}
                    placeholder="you@example.com"
                    className="flex-1 rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white outline-none focus:border-blue-500"
                  />
                  <button
                    type="button"
                    onClick={handleSendCode}
                    disabled={sendingCode}
                    className="shrink-0 rounded-lg border border-slate-700 bg-slate-800 px-3 py-2 text-xs font-medium text-slate-200 hover:bg-slate-700 disabled:opacity-50"
                  >
                    {sendingCode ? "发送中..." : codeSent ? "重发" : "发送验证码"}
                  </button>
                </div>
              </div>

              <div>
                <label className="mb-1.5 block text-xs font-medium text-slate-300">
                  邮箱验证码
                </label>
                <input
                  type="text"
                  value={verificationCode}
                  onChange={(e) => setVerificationCode(e.target.value)}
                  placeholder="输入收到的验证码"
                  className="w-full rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white outline-none focus:border-blue-500"
                />
              </div>
            </>
          )}

          {error && (
            <div className="rounded-lg border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-xs text-rose-200">
              {error}
            </div>
          )}

          {notice && (
            <div className="rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-3 py-2 text-xs text-emerald-200">
              {notice}
            </div>
          )}

          <button
            type="submit"
            disabled={submitting}
            className="flex w-full items-center justify-center gap-2 rounded-lg bg-blue-600 px-4 py-2.5 text-sm font-medium text-white transition hover:bg-blue-500 disabled:opacity-60"
          >
            {submitting && <Loader2 className="h-4 w-4 animate-spin" />}
            {mode === "login" ? "登录并继续" : "注册并登录"}
          </button>
        </form>

        <div className="mt-5 flex items-center justify-center gap-1.5 text-[11px] text-slate-500">
          <ShieldCheck className="h-3.5 w-3.5" />
          <span>登录凭据仅保存在系统钥匙串中，不写入明文文件</span>
        </div>
      </div>
    </div>
  );
}
