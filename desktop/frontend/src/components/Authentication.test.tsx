// @vitest-environment jsdom
import { render } from "@solidjs/web";
import { afterEach, beforeEach, expect, it, vi } from "vite-plus/test";
import { flush, type ComponentProps } from "solid-js";
import type { API, Schema } from "../api";
import Authentication from "./Authentication";

const api = {
  auth: vi.fn<API["auth"]>(async () => ({ status: "unauthenticated" })),
  login: vi.fn<API["login"]>(async () => ({ status: "authenticated" })),
  check: vi.fn<API["check"]>(async () => ({ status: "unauthenticated" })),
  register: vi.fn<API["register"]>(async () => ({ registered: true })),
  webauthn: vi.fn<API["webauthn"]>(async () => ({ registered: false })),
  deleteWebAuthn: vi.fn<API["deleteWebAuthn"]>(async () => ({ registered: false })),
};
const onLogin = vi.fn();
let dispose: (() => void) | undefined;

beforeEach(() => {
  vi.resetAllMocks();
  vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new Error("Unexpected network request")));
});

afterEach(() => {
  dispose?.();
  document.body.replaceChildren();
  expect(fetch).not.toHaveBeenCalled();
  vi.unstubAllGlobals();
});

function mount(authenticationAPI: ComponentProps<typeof Authentication>["api"] = api) {
  dispose = render(
    () => <Authentication api={authenticationAPI} title="認証" onLogin={onLogin} />,
    document.body,
  );
}

async function click(label: string) {
  let button: HTMLButtonElement | undefined;
  await vi.waitFor(() => {
    button = [...document.querySelectorAll("button")].find((item) => item.textContent === label);
    expect(button).toBeDefined();
    expect(button?.disabled).toBe(false);
  });
  button!.click();
}

it.each([
  ["authenticated", "ログイン済み", "認証状態を確認", "rotate-cw", "check"],
  ["unauthenticated", "未ログイン", "ブラウザでログイン", "log-in", "circle-slash"],
  ["unknown", "認証未確認", "認証状態を確認", "rotate-cw", "circle-dashed"],
] satisfies [Schema["Authentication"]["status"], string, string, string, string][])(
  "shows the %s state beside the title and labels the button with its action",
  async (status, label, action, icon, statusIcon) => {
    api.auth.mockResolvedValueOnce({ status });
    mount();
    await vi.waitFor(() =>
      expect(
        document.querySelector<HTMLButtonElement>(".authentication-action-button")?.disabled,
      ).toBe(false),
    );
    const button = document.querySelector<HTMLButtonElement>(".authentication-action-button")!;
    const heading = document.querySelector(".authentication-title")!;
    const indicator = heading.querySelector('[role="img"]')!;
    expect(heading.tagName).toBe("DIV");
    expect(heading.textContent).toBe("認証");
    expect(heading.firstElementChild).toBe(indicator);
    expect(indicator.getAttribute("data-status")).toBe(status);
    expect(indicator.getAttribute("aria-label")).toBe(label);
    expect(indicator.getAttribute("title")).toBe(label);
    expect(indicator.querySelectorAll("svg")).toHaveLength(1);
    expect(indicator.querySelector(`.lucide-${statusIcon}`)?.getAttribute("aria-hidden")).toBe(
      "true",
    );
    expect(button.textContent).toBe(action);
    expect(button.title).toBe(action);
    expect(button.getAttribute("aria-label")).toBe(action);
    expect(button.getAttribute("aria-busy")).toBe("false");
    expect(button.querySelector(`.lucide-${icon}`)?.getAttribute("aria-hidden")).toBe("true");
    expect(button.querySelector(".authentication-spinner")).toBeNull();
    expect(document.querySelectorAll(".authentication-action-button")).toHaveLength(1);
    const live = document.querySelector('section > [role="status"]')!;
    expect(live.textContent).toBe("");
    expect(live.closest("[aria-busy]")).toBeNull();
    const device = document.querySelector<HTMLButtonElement>(".authentication-device button")!;
    expect(device.classList.contains("app-button")).toBe(true);
    expect(device.querySelector(".lucide-key")?.getAttribute("aria-hidden")).toBe("true");
    expect(device.querySelector(".lucide-trash")).toBeNull();
    expect(device.disabled).toBe(status !== "authenticated");
    expect(device.closest(".authentication-device")?.hasAttribute("inert")).toBe(
      status !== "authenticated",
    );
    expect(device.closest(".authentication-device")?.getAttribute("data-expanded")).toBe(
      status === "authenticated" ? "true" : "false",
    );
    const login = document.querySelector(".authentication-login-button");
    expect(login === null).toBe(status === "unauthenticated");
    expect([...document.querySelectorAll(".authentication-buttons button")]).toEqual(
      status === "unauthenticated" ? [device, button] : [device, button, login],
    );
    if (status !== "authenticated") device.click();
    expect(api.register).not.toHaveBeenCalled();
    expect(document.querySelector(".authentication")?.getAttribute("data-expanded")).toBe(
      status === "authenticated" ? "false" : "true",
    );
    expect(document.querySelector("details, summary")).toBeNull();
    expect(api.login).not.toHaveBeenCalled();
    expect(api.check).not.toHaveBeenCalled();
    expect(onLogin).not.toHaveBeenCalled();
  },
);

it("disables authentication actions while checking the initial state", async () => {
  api.auth.mockReturnValueOnce(new Promise(() => {}));
  mount();
  await vi.waitFor(() =>
    expect(
      document.querySelector<HTMLButtonElement>(".authentication-action-button")?.disabled,
    ).toBe(true),
  );
  const button = document.querySelector<HTMLButtonElement>(".authentication-action-button")!;
  expect(button.textContent).toBe("読み込み中");
  expect(button.getAttribute("aria-busy")).toBe("true");
  expect(button.getAttribute("aria-label")).toBe("読み込み中");
  expect(button.title).toBe("読み込み中");
  expect(button.querySelector(".authentication-spinner.lucide-loader-circle")).not.toBeNull();
  const live = document.querySelector('[role="status"]')!;
  expect(live.textContent).toBe("読み込み中");
  expect(live.getAttribute("aria-live")).toBe("polite");
  expect(live.getAttribute("aria-atomic")).toBe("true");
  expect(live.closest("[aria-busy]")).toBeNull();
  expect(button.querySelector('[role="status"]')).toBeNull();
  expect(document.querySelector(".authentication-state")?.getAttribute("aria-label")).toBe(
    "認証未確認",
  );
  expect(document.querySelector(".authentication-title .authentication-spinner")).toBeNull();
  expect(document.querySelector(".operation-feedback")).toBeNull();
  expect([...document.querySelectorAll("button")].every((button) => button.disabled)).toBe(true);
  button.click();
  expect(api.check).not.toHaveBeenCalled();
  expect(api.login).not.toHaveBeenCalled();
});

it("shows initial failures and retries by checking rather than logging in", async () => {
  api.auth.mockRejectedValueOnce(new Error("認証状態を取得できませんでした。"));
  mount();
  await vi.waitFor(() =>
    expect(document.querySelector('[role="alert"]')?.textContent).toContain(
      "認証状態を取得できませんでした。",
    ),
  );
  await click("認証状態を確認");
  await vi.waitFor(() =>
    expect(document.querySelector(".authentication-action-button")?.textContent).toBe(
      "ブラウザでログイン",
    ),
  );
  expect(api.check).toHaveBeenCalledOnce();
  expect(api.login).not.toHaveBeenCalled();
  expect(document.querySelector('[role="alert"]')).toBeNull();
  expect(onLogin).not.toHaveBeenCalled();
});

it.each([false, true])(
  "offers browser login after an initial check failure with credential support=%s",
  async (credentials) => {
    api.auth.mockRejectedValueOnce(new Error("Authentication check timed out"));
    mount(credentials ? api : { auth: api.auth, login: api.login, check: api.check });
    await vi.waitFor(() =>
      expect(document.querySelector('[role="alert"]')?.textContent).toContain(
        "Authentication check timed out",
      ),
    );
    expect(document.querySelector(".authentication-state")?.getAttribute("data-status")).toBe(
      "unknown",
    );
    expect(document.querySelector(".authentication-action-button")?.textContent).toBe(
      "認証状態を確認",
    );
    expect(api.login).not.toHaveBeenCalled();
    await click("ブラウザでログイン");
    await vi.waitFor(() => expect(onLogin).toHaveBeenCalledOnce());
    expect(api.login).toHaveBeenCalledOnce();
    expect(api.check).not.toHaveBeenCalled();
    expect(document.querySelector('[role="alert"]')).toBeNull();
    expect(document.querySelector(".authentication-login-button")).not.toBeNull();
    expect(document.querySelector(".authentication-state")?.getAttribute("data-status")).toBe(
      "authenticated",
    );
  },
);

it.each(["unknown", "authenticated"] as const)(
  "preserves the %s state and allows browser login after a check failure",
  async (status) => {
    api.auth.mockResolvedValueOnce({ status });
    api.check.mockRejectedValueOnce(new Error("Authentication check failed"));
    mount();
    await click("認証状態を確認");
    await vi.waitFor(() =>
      expect(document.querySelector('[role="alert"]')?.textContent).toContain(
        "Authentication check failed",
      ),
    );
    expect(document.querySelector(".authentication-state")?.getAttribute("data-status")).toBe(
      status,
    );
    expect(document.querySelector(".authentication-action-button")?.textContent).toBe(
      "認証状態を確認",
    );
    expect(api.login).not.toHaveBeenCalled();
    await click("ブラウザでログイン");
    await vi.waitFor(() => expect(onLogin).toHaveBeenCalledOnce());
    expect(api.login).toHaveBeenCalledOnce();
    expect(api.check).toHaveBeenCalledOnce();
    expect(document.querySelector('[role="alert"]')).toBeNull();
    expect(document.querySelector(".authentication-login-button")).not.toBeNull();
  },
);

it.each(["authenticated", "unauthenticated", "unknown"] as const)(
  "offers deletion instead of registration for saved credentials when %s",
  async (status) => {
    api.auth.mockResolvedValueOnce({ status });
    api.webauthn.mockResolvedValueOnce({ registered: true });
    mount();
    await vi.waitFor(() =>
      expect(document.querySelector(".authentication-buttons")?.textContent).toContain(
        "認証デバイスを削除",
      ),
    );
    expect(document.querySelector(".authentication-buttons")?.textContent).not.toContain(
      "認証デバイスを登録",
    );
    expect(document.querySelector(".authentication-device .lucide-key")).toBeNull();
    expect(
      document.querySelector(".authentication-device .lucide-trash")?.getAttribute("aria-hidden"),
    ).toBe("true");
  },
);

it.each(["authenticated", "unauthenticated", "unknown"] as const)(
  "omits WebAuthn settings for a %s provider without credential support",
  async (status) => {
    api.auth.mockResolvedValueOnce({ status });
    mount({ auth: api.auth, login: api.login, check: api.check });
    await vi.waitFor(() =>
      expect(
        document.querySelector<HTMLButtonElement>(".authentication-action-button")?.disabled,
      ).toBe(false),
    );
    expect(document.querySelectorAll("button")).toHaveLength(status === "unauthenticated" ? 1 : 2);
    expect(document.querySelector("details")).toBeNull();
    expect(api.webauthn).not.toHaveBeenCalled();
  },
);

it("updates the same button and notifies the parent after login", async () => {
  mount();
  await click("ブラウザでログイン");
  const button = document.querySelector<HTMLButtonElement>(".authentication-action-button")!;
  await vi.waitFor(() => expect(button.textContent).toBe("認証状態を確認"));
  expect(document.querySelector(".authentication-state")?.getAttribute("aria-label")).toBe(
    "ログイン済み",
  );
  expect(document.querySelector(".authentication-title .lucide-check")).not.toBeNull();
  expect(button.title).toBe("認証状態を確認");
  expect(button.querySelector(".lucide-rotate-cw")).not.toBeNull();
  expect(button.querySelector(".lucide-log-in")).toBeNull();
  expect(api.login).toHaveBeenCalledOnce();
  expect(api.check).not.toHaveBeenCalled();
  expect(onLogin).toHaveBeenCalledOnce();
});

it.each(["unknown", "authenticated"] as const)(
  "checks the %s state and switches to login when the session is unauthenticated",
  async (status) => {
    api.auth.mockResolvedValueOnce({ status });
    mount();
    await click("認証状態を確認");
    await vi.waitFor(() =>
      expect(document.querySelector(".authentication-action-button")?.textContent).toBe(
        "ブラウザでログイン",
      ),
    );
    expect(document.querySelector(".authentication-state")?.getAttribute("aria-label")).toBe(
      "未ログイン",
    );
    expect(document.querySelector(".authentication-title .lucide-circle-slash")).not.toBeNull();
    const device = document.querySelector<HTMLButtonElement>(".authentication-device button")!;
    expect(device.disabled).toBe(true);
    expect(device.closest(".authentication-device")?.getAttribute("data-expanded")).toBe("false");
    expect(device.closest(".authentication-device")?.hasAttribute("inert")).toBe(true);
    expect(api.check).toHaveBeenCalledOnce();
    expect(api.login).not.toHaveBeenCalled();
    expect(onLogin).not.toHaveBeenCalled();
    expect(document.querySelector(".authentication-action-button .lucide-log-in")).not.toBeNull();
    await click("ブラウザでログイン");
    await vi.waitFor(() => expect(onLogin).toHaveBeenCalledOnce());
    expect(api.login).toHaveBeenCalledOnce();
    expect(api.check).toHaveBeenCalledOnce();
  },
);

it("checks authentication without notifying the parent of a login", async () => {
  api.auth.mockResolvedValueOnce({ status: "unknown" });
  api.check.mockResolvedValueOnce({ status: "authenticated" });
  mount();
  await click("認証状態を確認");
  await vi.waitFor(() =>
    expect(document.querySelector(".authentication-state")?.getAttribute("aria-label")).toBe(
      "ログイン済み",
    ),
  );
  expect(document.querySelector(".authentication-action-button")?.textContent).toBe(
    "認証状態を確認",
  );
  expect(api.check).toHaveBeenCalledOnce();
  expect(api.login).not.toHaveBeenCalled();
  expect(onLogin).not.toHaveBeenCalled();
});

it.each(["unknown", "authenticated"] as const)(
  "keeps browser login available before and after a successful check from the %s state",
  async (status) => {
    api.auth.mockResolvedValueOnce({ status });
    api.check.mockResolvedValueOnce({ status: "authenticated" });
    let finish!: () => void;
    const result = new Promise<Schema["Authentication"]>((resolve) => {
      finish = () => resolve({ status: "authenticated" });
    });
    api.login.mockReturnValueOnce(result);
    mount({ auth: api.auth, login: api.login, check: api.check });
    const login = document.querySelector<HTMLButtonElement>(".authentication-login-button")!;
    await vi.waitFor(() => expect(login.disabled).toBe(false));
    expect(login.textContent).toBe("ブラウザでログイン");
    expect(document.querySelector('[role="alert"]')).toBeNull();
    await click("認証状態を確認");
    flush();
    const check = document.querySelector<HTMLButtonElement>(".authentication-action-button")!;
    await vi.waitFor(() => {
      expect(check.disabled).toBe(false);
      expect(login.disabled).toBe(false);
    });
    expect(api.check).toHaveBeenCalledOnce();
    expect(api.login).not.toHaveBeenCalled();
    expect(document.querySelector(".authentication-state")?.getAttribute("data-status")).toBe(
      "authenticated",
    );
    expect(document.querySelector(".authentication-login-button")).toBe(login);
    expect(login.disabled).toBe(false);
    login.click();
    flush();
    expect(login.disabled).toBe(true);
    expect(check.disabled).toBe(true);
    login.click();
    check.click();
    expect(api.login).toHaveBeenCalledOnce();
    expect(api.check).toHaveBeenCalledOnce();
    finish();
    await vi.waitFor(() => {
      expect(onLogin).toHaveBeenCalledOnce();
      expect(login.disabled).toBe(false);
    });
    expect(document.querySelector(".authentication-login-button")).toBe(login);
    expect(check.textContent).toBe("認証状態を確認");
    expect(document.querySelector('[role="alert"]')).toBeNull();
  },
);

it("registers and deletes credentials", async () => {
  api.auth.mockResolvedValue({ status: "authenticated" });
  mount();
  await click("認証デバイスを登録");
  const device = document.querySelector<HTMLButtonElement>(".authentication-device button")!;
  await vi.waitFor(() => expect(device.textContent).toBe("認証デバイスを削除"));
  expect(device.querySelector(".lucide-key")).toBeNull();
  expect(device.querySelector(".lucide-trash")?.getAttribute("aria-hidden")).toBe("true");
  expect(device.classList.contains("app-button")).toBe(true);
  expect(document.querySelector(".authentication-buttons")?.querySelector("button")).toBe(device);
  await click("認証デバイスを削除");
  await vi.waitFor(() =>
    expect(document.querySelector(".authentication-buttons")?.textContent).toContain(
      "認証デバイスを登録",
    ),
  );
  expect(device.querySelector(".lucide-key")?.getAttribute("aria-hidden")).toBe("true");
  expect(device.querySelector(".lucide-trash")).toBeNull();
  expect(api.register).toHaveBeenCalledOnce();
  expect(api.deleteWebAuthn).toHaveBeenCalledOnce();
  expect(onLogin).not.toHaveBeenCalled();
});

it("collapses device actions after deleting credentials without an authenticated session", async () => {
  api.webauthn.mockResolvedValueOnce({ registered: true });
  mount();
  await click("認証デバイスを削除");
  await vi.waitFor(() =>
    expect(
      document.querySelector<HTMLButtonElement>(".authentication-action-button")?.disabled,
    ).toBe(false),
  );
  const device = document.querySelector<HTMLButtonElement>(".authentication-device button")!;
  expect(device.textContent).toBe("認証デバイスを登録");
  expect(device.disabled).toBe(true);
  expect(device.closest(".authentication-device")?.hasAttribute("inert")).toBe(true);
  expect(device.closest(".authentication-device")?.getAttribute("data-expanded")).toBe("false");
  device.click();
  expect(api.deleteWebAuthn).toHaveBeenCalledOnce();
  expect(api.register).not.toHaveBeenCalled();
});

it.each([0, 12])(
  "shows credential progress with total=%s inside the button and restores its action",
  async (total) => {
    let finish!: () => void;
    const result = new Promise<Awaited<ReturnType<API["register"]>>>((resolve) => {
      finish = () => resolve({ registered: true });
    });
    api.register.mockImplementationOnce((observe) => {
      observe?.onStatus?.({
        attempt: 1,
        status: "running",
        progress: { stage: "registering", completed: 3, total },
      });
      return result;
    });
    api.auth.mockResolvedValue({ status: "authenticated" });
    mount();
    await click("認証デバイスを登録");
    const button = document.querySelector<HTMLButtonElement>(".authentication-action-button")!;
    const label = total ? "認証デバイスを登録中 3 / 12" : "認証デバイスを登録中";
    await vi.waitFor(() => expect(button.textContent).toBe(label));
    expect(button.title).toBe(label);
    expect(button.getAttribute("aria-label")).toBe(label);
    expect(button.querySelector(".authentication-spinner")).not.toBeNull();
    expect(document.querySelector(".operation-feedback")).toBeNull();
    const live = document.querySelector('[role="status"]')!;
    expect(live.textContent).toBe(label);
    expect(live.closest("[aria-busy]")).toBeNull();
    expect(button.querySelector('[role="status"]')).toBeNull();

    finish();
    await vi.waitFor(() => expect(button.disabled).toBe(false));
    expect(button.textContent).toBe("認証状態を確認");
    expect(button.title).toBe("認証状態を確認");
    expect(button.querySelector(".authentication-spinner")).toBeNull();
    expect(button.querySelector(".lucide-rotate-cw")).not.toBeNull();
    expect(document.querySelector('[role="status"]')).toBe(live);
    expect(live.textContent).toBe("");
    expect(onLogin).not.toHaveBeenCalled();
  },
);

it.each([
  ["unauthenticated", "ブラウザでログイン", "login", "未ログイン"],
  ["unknown", "認証状態を確認", "check", "認証未確認"],
  ["authenticated", "認証状態を確認", "check", "ログイン済み"],
] satisfies [Schema["Authentication"]["status"], string, "login" | "check", string][])(
  "displays progress and prevents duplicate actions from the %s state",
  async (status, label, action, statusLabel) => {
    api.auth.mockResolvedValueOnce({ status });
    api[action].mockImplementationOnce((observe) => {
      observe?.onStatus?.({
        attempt: 1,
        status: "running",
        progress: { stage: "authenticating", completed: 0, total: 1 },
      });
      return new Promise(() => {});
    });
    mount();
    await click(label);
    const indicator = document.querySelector(".authentication-state")!;
    await vi.waitFor(() =>
      expect(document.querySelector('[role="status"]')?.textContent).toContain("認証中"),
    );
    expect([...document.querySelectorAll("button")].every((button) => button.disabled)).toBe(true);
    const button = document.querySelector<HTMLButtonElement>(".authentication-action-button")!;
    expect(button.getAttribute("aria-busy")).toBe("true");
    expect(document.querySelector(".authentication")?.getAttribute("data-expanded")).toBe("true");
    expect(button.textContent).toBe("認証中 0 / 1");
    expect(button.title).toBe("認証中 0 / 1");
    expect(button.getAttribute("aria-label")).toBe("認証中 0 / 1");
    expect(button.querySelector(".authentication-spinner")).not.toBeNull();
    expect(button.querySelector('[role="status"]')).toBeNull();
    expect(document.querySelector('[role="status"]')?.closest("[aria-busy]")).toBeNull();
    expect(indicator.getAttribute("aria-label")).toBe(statusLabel);
    expect(document.querySelector(".authentication-title .authentication-spinner")).toBeNull();
    expect(document.querySelector(".operation-feedback")).toBeNull();
    button.click();
    expect(api[action]).toHaveBeenCalledOnce();
    expect(api[action === "login" ? "check" : "login"]).not.toHaveBeenCalled();
    expect(onLogin).not.toHaveBeenCalled();
  },
);

it.each([
  ["unauthenticated", "ブラウザでログイン", "login"],
  ["authenticated", "認証状態を確認", "check"],
] satisfies [Schema["Authentication"]["status"], string, "login" | "check"][])(
  "shows action failures from the %s state and enables retrying",
  async (status, label, action) => {
    api.auth.mockResolvedValueOnce({ status });
    api[action].mockRejectedValueOnce(new Error("認証に失敗しました。"));
    mount();
    await click(label);
    await vi.waitFor(() =>
      expect(document.querySelector('[role="alert"]')?.textContent).toContain(
        "認証に失敗しました。",
      ),
    );
    const button = document.querySelector<HTMLButtonElement>(".authentication-action-button")!;
    expect(button.textContent).toBe(label);
    expect(button.disabled).toBe(false);
    expect(document.querySelector(".authentication")?.getAttribute("data-expanded")).toBe("true");
    expect(button.getAttribute("aria-busy")).toBe("false");
    expect(button.querySelector(".authentication-spinner")).toBeNull();
    expect(button.querySelector('[role="alert"]')).toBeNull();
    expect(document.querySelector(".authentication-login-button") !== null).toBe(
      action === "check",
    );
    if (action === "login") {
      expect(
        [...document.querySelectorAll("button")].filter(
          (item) => item.textContent === "ブラウザでログイン",
        ),
      ).toHaveLength(1);
    }
    expect(onLogin).not.toHaveBeenCalled();
  },
);
