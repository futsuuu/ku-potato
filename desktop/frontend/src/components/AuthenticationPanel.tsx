import type { API } from "../api";
import Authentication from "./Authentication";

export default function AuthenticationPanel(props: { api: API; onLogin?: () => void }) {
  return (
    <section class="authentication-panel" aria-label="認証" tabindex="0">
      <Authentication api={props.api} title="統合認証システム" onLogin={props.onLogin} />
      <Authentication api={props.api.google} title="Google（@g.kogakuin.jp）" />
    </section>
  );
}
