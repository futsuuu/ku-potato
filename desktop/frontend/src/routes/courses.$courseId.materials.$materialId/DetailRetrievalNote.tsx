import { Show } from "solid-js";
import { formatDate } from "../../format";

export default function DetailRetrievalNote(props: {
  archived: boolean;
  retrievedAt?: string | null;
}) {
  return (
    <Show when={props.retrievedAt}>
      {(retrievedAt) => (
        <small class="muted-note">
          {props.archived ? "過去の取得データ: " : "詳細の取得日時: "}
          <time class="tnum" datetime={retrievedAt()}>
            {formatDate(retrievedAt())}
          </time>
          {props.archived ? "取得" : ""}
        </small>
      )}
    </Show>
  );
}
