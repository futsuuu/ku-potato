import { For, Show } from "solid-js";
import type { Schema } from "../../api";
import { formatDate, questionnaireStatuses } from "../../format";
import BudouxText from "../../components/BudouxText";
import DetailRetrievalNote from "./DetailRetrievalNote";

const questionKinds: Record<Schema["QuestionnaireQuestionKind"], string> = {
  "single-choice": "単一選択",
  "multiple-choice": "複数選択",
  "free-response": "自由記述",
  unknown: "形式不明",
};

function formatCorrection(questionnaire: Schema["Questionnaire"]) {
  switch (questionnaire.correctionMode) {
    case "not-allowed":
      return "不可";
    case "unlimited":
      return "回数制限なし";
    case "limited":
      return `${questionnaire.correctionLimit}回まで`;
    case "unknown":
      return "不明";
  }
}

export default function QuestionnaireContent(props: {
  questionnaire: Schema["Questionnaire"];
  archived: boolean;
}) {
  return (
    <section class="material-detail-section">
      <h2 class="section-heading">アンケート詳細</h2>
      <DetailRetrievalNote
        archived={props.archived}
        retrievedAt={props.questionnaire.retrievedAt}
      />
      <dl class="material-detail-facts">
        <dt>回答状況</dt>
        <dd>{questionnaireStatuses[props.questionnaire.status]}</dd>
        <dt>匿名種別</dt>
        <dd>
          {props.questionnaire.anonymous == null
            ? "不明"
            : props.questionnaire.anonymous
              ? "匿名"
              : "記名"}
        </dd>
        <dt>公開開始</dt>
        <dd class="tnum">{formatDate(props.questionnaire.opensAt)}</dd>
        <dt>公開終了</dt>
        <dd class="tnum">{formatDate(props.questionnaire.closesAt)}</dd>
        <dt>結果公開</dt>
        <dd class="tnum">{formatDate(props.questionnaire.resultsAvailableAt)}</dd>
        <dt>回答の訂正</dt>
        <dd class="tnum">{formatCorrection(props.questionnaire)}</dd>
      </dl>
      <h3>設問</h3>
      <Show
        when={props.questionnaire.questions.length > 0}
        fallback={<p class="no-content">取得した詳細に設問はありません。</p>}
      >
        <ol class="questionnaire-questions">
          <For each={props.questionnaire.questions}>
            {(question) => (
              <li>
                <p class="material-detail-text">
                  <BudouxText text={question.prompt} />
                </p>
                <small class="muted-note">
                  {questionKinds[question.kind]}
                  {question.required ? "・必須" : ""}
                </small>
                <Show when={question.description}>
                  {(description) => (
                    <p class="material-detail-text">
                      <BudouxText text={description()} />
                    </p>
                  )}
                </Show>
                <Show when={question.choices.length > 0}>
                  <ul>
                    <For each={question.choices}>
                      {(choice) => (
                        <li class="material-detail-text">
                          <BudouxText text={choice} />
                        </li>
                      )}
                    </For>
                  </ul>
                </Show>
              </li>
            )}
          </For>
        </ol>
      </Show>
    </section>
  );
}
