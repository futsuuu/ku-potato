import { createEffect, createSignal, Show, untrack } from "solid-js";
import Check from "@lucide/solid/icons/check";
import CircleDashed from "@lucide/solid/icons/circle-dashed";
import CircleSlash from "@lucide/solid/icons/circle-slash";
import Key from "@lucide/solid/icons/key";
import LoaderCircle from "@lucide/solid/icons/loader-circle";
import LogIn from "@lucide/solid/icons/log-in";
import RotateCw from "@lucide/solid/icons/rotate-cw";
import Trash from "@lucide/solid/icons/trash";
import type { API, Schema } from "../api";
import { createOperation } from "../operation";
import { stages } from "../format";

type AuthenticationAPI = Pick<API, "auth" | "login" | "check"> &
  Partial<Pick<API, "register" | "webauthn" | "deleteWebAuthn">>;

export default function Authentication(props: {
  api: AuthenticationAPI;
  title: string;
  onLogin?: () => void;
}) {
  const [state, setState] = createSignal<Schema["Authentication"]>({ status: "unknown" });
  const [registered, setRegistered] = createSignal(false);
  const operation = createOperation<Schema["Authentication"]>();
  const action = () => (state().status === "unauthenticated" ? "login" : "check");
  const actionLabel = () => (action() === "login" ? "ブラウザでログイン" : "認証状態を確認");
  const deviceAvailable = () =>
    registered()
      ? !!props.api.deleteWebAuthn
      : !!props.api.register && state().status === "authenticated";
  const statusLabel = () =>
    state().status === "authenticated"
      ? "ログイン済み"
      : state().status === "unauthenticated"
        ? "未ログイン"
        : "認証未確認";
  const buttonLabel = () => {
    if (!operation.pending()) return actionLabel();
    const progress = operation.status()?.progress;
    const stage = progress ? stages[progress.stage] : "読み込み中";
    return progress && progress.total > 0
      ? `${stage} ${progress.completed} / ${progress.total}`
      : stage;
  };
  async function authenticate(kind: "login" | "check" | "register" | "deleteWebAuthn") {
    const api = untrack(() => props.api);
    const result = await operation.run(async (observe) => {
      if (kind === "register") {
        await api.register?.(observe);
        setRegistered(true);
        return api.auth();
      }
      if (kind === "deleteWebAuthn") {
        await api.deleteWebAuthn?.(observe);
        setRegistered(false);
        return api.auth();
      }
      return api[kind](observe);
    });
    if (result) {
      setState(result);
      if (kind === "login") props.onLogin?.();
    }
  }
  createEffect(
    () => props.api,
    (api) => {
      void operation
        .run(async () => {
          const [state, credential] = await Promise.all([api.auth(), api.webauthn?.()]);
          if (credential) setRegistered(credential.registered);
          return state;
        })
        .then((result) => {
          if (result) setState(result);
        });
    },
  );
  return (
    <section
      class="authentication"
      aria-label={props.title}
      data-expanded={
        state().status !== "authenticated" || operation.pending() || operation.error()
          ? "true"
          : "false"
      }
    >
      <div class="authentication-title">
        <span
          class="authentication-state"
          data-status={state().status}
          role="img"
          aria-label={statusLabel()}
          title={statusLabel()}
        >
          <Show
            when={state().status === "authenticated"}
            fallback={
              <Show
                when={state().status === "unauthenticated"}
                fallback={<CircleDashed class="icon" aria-hidden="true" />}
              >
                <CircleSlash class="icon" aria-hidden="true" />
              </Show>
            }
          >
            <Check class="icon" aria-hidden="true" />
          </Show>
        </span>
        {props.title}
      </div>
      <div class="authentication-actions">
        <div class="authentication-buttons">
          <Show when={props.api.register || props.api.deleteWebAuthn}>
            <div
              class="authentication-device"
              data-expanded={deviceAvailable() ? "true" : "false"}
              inert={!deviceAvailable()}
            >
              <div class="authentication-device-content">
                <button
                  class="app-button"
                  disabled={operation.pending() || !deviceAvailable()}
                  onClick={() => void authenticate(registered() ? "deleteWebAuthn" : "register")}
                >
                  <Show when={!registered()} fallback={<Trash class="icon" aria-hidden="true" />}>
                    <Key class="icon" aria-hidden="true" />
                  </Show>
                  {registered() ? "認証デバイスを削除" : "認証デバイスを登録"}
                </button>
              </div>
            </div>
          </Show>
          <button
            class="app-button authentication-action-button"
            title={buttonLabel()}
            aria-label={buttonLabel()}
            aria-busy={operation.pending() ? "true" : "false"}
            disabled={operation.pending()}
            onClick={() => void authenticate(action())}
          >
            <Show
              when={operation.pending()}
              fallback={
                <Show
                  when={action() === "login"}
                  fallback={<RotateCw class="icon" aria-hidden="true" />}
                >
                  <LogIn class="icon" aria-hidden="true" />
                </Show>
              }
            >
              <LoaderCircle class="icon authentication-spinner" aria-hidden="true" />
            </Show>
            <span class="authentication-status tnum">{buttonLabel()}</span>
          </button>
          <Show when={action() !== "login"}>
            <button
              class="app-button authentication-login-button"
              disabled={operation.pending()}
              onClick={() => void authenticate("login")}
            >
              <LogIn class="icon" aria-hidden="true" />
              ブラウザでログイン
            </button>
          </Show>
        </div>
      </div>
      <span class="visually-hidden" role="status" aria-live="polite" aria-atomic="true">
        {operation.pending() ? buttonLabel() : ""}
      </span>
      <Show when={operation.error()}>
        <p class="error-message" role="alert">
          {operation.error()}
        </p>
      </Show>
    </section>
  );
}
