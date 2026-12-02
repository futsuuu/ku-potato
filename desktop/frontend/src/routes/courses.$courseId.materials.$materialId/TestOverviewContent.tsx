import { Show } from "solid-js";
import type { Schema } from "../../api";
import { formatDate, testStatuses } from "../../format";
import BudouxText from "../../components/BudouxText";
import DetailRetrievalNote from "./DetailRetrievalNote";

function formatQuantity(value: number | null | undefined, unit: string) {
  return value == null ? "不明" : `${value}${unit}`;
}

export default function TestOverviewContent(props: {
  overview: Schema["TestOverview"];
  archived: boolean;
}) {
  return (
    <section class="material-detail-section">
      <h2 class="section-heading">テスト概要</h2>
      <DetailRetrievalNote archived={props.archived} retrievedAt={props.overview.retrievedAt} />
      <dl class="material-detail-facts">
        <dt>実施状況</dt>
        <dd>{testStatuses[props.overview.status]}</dd>
        <dt>問題数</dt>
        <dd class="tnum">{formatQuantity(props.overview.questionCount, "問")}</dd>
        <dt>満点</dt>
        <dd class="tnum">{formatQuantity(props.overview.maximumScore, "点")}</dd>
        <dt>制限時間</dt>
        <dd class="tnum">{formatQuantity(props.overview.timeLimitMinutes, "分")}</dd>
        <dt>公開開始</dt>
        <dd class="tnum">{formatDate(props.overview.opensAt)}</dd>
        <dt>公開終了</dt>
        <dd class="tnum">{formatDate(props.overview.closesAt)}</dd>
        <dt>提出期限</dt>
        <dd class="tnum">{formatDate(props.overview.submissionDueAt)}</dd>
        <dt>結果公開</dt>
        <dd class="tnum">{formatDate(props.overview.resultsAvailableAt)}</dd>
        <dt>今回の実施回次</dt>
        <dd class="tnum">{formatQuantity(props.overview.attemptNumber, "回目")}</dd>
        <dt>残りの実施回数</dt>
        <dd class="tnum">{formatQuantity(props.overview.remainingAttempts, "回")}</dd>
      </dl>
      <Show when={props.overview.precautions}>
        {(precautions) => (
          <>
            <h3 class="section-heading">注意事項</h3>
            <p class="material-detail-text">
              <BudouxText text={precautions()} />
            </p>
          </>
        )}
      </Show>
    </section>
  );
}
